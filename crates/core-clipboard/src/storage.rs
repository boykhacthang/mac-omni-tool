//! SQLite WAL persistence layer for the 1,000-item ring-buffer Clipboard Manager.

use crate::codec::{base64_encode, now_unix_ms};
use crate::ffi::*;
use crate::models::{
    default_clipboard_excluded_apps, ClipboardItem, ClipboardPageResult, ClipboardSettings,
    ClipboardStats, MAX_CLIPBOARD_ITEMS,
};
use std::ffi::{c_char, c_int, CStr, CString};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static CLIPBOARD_ENABLED: AtomicBool = AtomicBool::new(true);
static DB_CONN: OnceLock<Mutex<usize>> = OnceLock::new();
static CLIP_SETTINGS: OnceLock<Mutex<ClipboardSettings>> = OnceLock::new();
static RECORD_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn is_clipboard_enabled() -> bool {
    CLIPBOARD_ENABLED.load(Ordering::Relaxed)
}

pub fn set_clipboard_enabled(enabled: bool) {
    let was_enabled = CLIPBOARD_ENABLED.swap(enabled, Ordering::SeqCst);
    if enabled && !was_enabled {
        crate::pasteboard::sync_pasteboard_change_count();
    }
}

fn db_conn_mutex() -> &'static Mutex<usize> {
    DB_CONN.get_or_init(|| Mutex::new(0))
}

pub fn app_data_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let dir = PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("MacOmniTool");
    let _ = fs::create_dir_all(dir.join("clipboard_images"));
    dir
}

pub fn db_path() -> PathBuf {
    app_data_dir().join("clipboard_history.sqlite3")
}

pub fn images_dir() -> PathBuf {
    app_data_dir().join("clipboard_images")
}

fn settings_path() -> PathBuf {
    app_data_dir().join("clipboard_settings.json")
}

fn settings_mutex() -> &'static Mutex<ClipboardSettings> {
    CLIP_SETTINGS.get_or_init(|| {
        let path = settings_path();
        let loaded = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<ClipboardSettings>(&s).ok())
            .unwrap_or_default();
        if !path.exists() {
            if let Ok(json) = serde_json::to_string_pretty(&loaded) {
                let _ = fs::write(&path, json);
            }
        }
        Mutex::new(loaded)
    })
}

pub fn get_clipboard_settings() -> ClipboardSettings {
    settings_mutex().lock().unwrap().clone()
}

pub fn update_clipboard_settings(mut settings: ClipboardSettings) -> ClipboardSettings {
    let mut cleaned = Vec::new();
    for b in settings.excluded_apps {
        let t = b.trim().to_string();
        if !t.is_empty() && !cleaned.iter().any(|e: &String| e.eq_ignore_ascii_case(&t)) {
            cleaned.push(t);
        }
    }
    settings.excluded_apps = cleaned;
    {
        let mut guard = settings_mutex().lock().unwrap();
        *guard = settings.clone();
    }
    if let Ok(json) = serde_json::to_string_pretty(&settings) {
        let _ = fs::write(settings_path(), json);
    }
    let _ = prune_expired_clipboard_items();
    settings
}

pub fn reset_clipboard_excluded_apps() -> ClipboardSettings {
    let mut cur = get_clipboard_settings();
    cur.excluded_apps = default_clipboard_excluded_apps();
    update_clipboard_settings(cur)
}

pub fn is_app_excluded_from_clipboard(bundle_id: &str) -> bool {
    let target = bundle_id.trim();
    if target.is_empty() {
        return false;
    }
    let guard = settings_mutex().lock().unwrap();
    guard
        .excluded_apps
        .iter()
        .any(|b| b.eq_ignore_ascii_case(target))
}

pub fn prune_expired_clipboard_items_before(cutoff_ms: i64) -> usize {
    let mut conn_guard = db_conn_mutex().lock().unwrap();
    let mut deleted = 0usize;
    unsafe {
        let Some(db) = get_or_open_db(&mut conn_guard) else {
            return 0;
        };
        if let Ok(sel_sql) = CString::new(format!(
            "SELECT id, image_path FROM clipboard_items WHERE is_pinned = 0 AND created_at < {};",
            cutoff_ms
        )) {
            let mut stmt: *mut Sqlite3Stmt = std::ptr::null_mut();
            let mut ids = Vec::new();
            if sqlite3_prepare_v2(db, sel_sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut())
                == SQLITE_OK
            {
                while sqlite3_step(stmt) == SQLITE_ROW {
                    let old_id = sqlite3_column_int64(stmt, 0);
                    let old_img = col_string(stmt, 1);
                    if !old_img.is_empty() {
                        let _ = fs::remove_file(&old_img);
                    }
                    ids.push(old_id);
                }
                sqlite3_finalize(stmt);
            }
            for old_id in ids {
                if let Ok(del_sql) =
                    CString::new(format!("DELETE FROM clipboard_items WHERE id = {};", old_id))
                {
                    if sqlite3_exec(
                        db,
                        del_sql.as_ptr(),
                        std::ptr::null(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    ) == SQLITE_OK
                    {
                        deleted += 1;
                    }
                }
            }
        }
    }
    deleted
}

pub fn prune_expired_clipboard_items() -> usize {
    let retention_days = get_clipboard_settings().retention_days;
    if retention_days == 0 {
        return 0;
    }
    let cutoff_ms = now_unix_ms() - (retention_days as i64) * 86_400_000;
    prune_expired_clipboard_items_before(cutoff_ms)
}

unsafe fn get_or_open_db(conn_slot: &mut usize) -> Option<*mut Sqlite3> {
    if *conn_slot != 0 {
        return Some(*conn_slot as *mut Sqlite3);
    }
    let c_path = CString::new(db_path().to_string_lossy().as_bytes()).ok()?;
    let mut db: *mut Sqlite3 = std::ptr::null_mut();
    if sqlite3_open(c_path.as_ptr(), &mut db) != SQLITE_OK {
        if !db.is_null() {
            sqlite3_close(db);
        }
        return None;
    }

    let init_sql = CString::new(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         PRAGMA cache_size=-2000;
         CREATE TABLE IF NOT EXISTS clipboard_items (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             kind TEXT NOT NULL,
             preview_text TEXT NOT NULL,
             full_text TEXT NOT NULL,
             image_path TEXT NOT NULL DEFAULT '',
             byte_size INTEGER NOT NULL DEFAULT 0,
             content_hash TEXT NOT NULL UNIQUE,
             source_app TEXT NOT NULL DEFAULT 'macOS',
             is_pinned INTEGER NOT NULL DEFAULT 0,
             created_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_clip_created ON clipboard_items(is_pinned DESC, created_at DESC);",
    )
    .ok()?;
    sqlite3_exec(
        db,
        init_sql.as_ptr(),
        std::ptr::null(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    *conn_slot = db as usize;
    Some(db)
}

unsafe fn col_string(stmt: *mut Sqlite3Stmt, col: c_int) -> String {
    let ptr = sqlite3_column_text(stmt, col);
    if ptr.is_null() {
        String::new()
    } else {
        CStr::from_ptr(ptr as *const c_char)
            .to_string_lossy()
            .into_owned()
    }
}

/// Insert or bump an item in SQLite and prune oldest unpinned items beyond 1,000.
pub fn record_clipboard_entry(
    kind: &str,
    full_text: &str,
    image_path: &str,
    byte_size: i64,
    content_hash: &str,
    source_app: &str,
) {
    let mut conn_guard = db_conn_mutex().lock().unwrap();
    let preview: String = full_text.chars().take(280).collect();
    let now = now_unix_ms();

    unsafe {
        let Some(db) = get_or_open_db(&mut conn_guard) else {
            return;
        };

        let upsert_sql = CString::new(
            "INSERT INTO clipboard_items (kind, preview_text, full_text, image_path, byte_size, content_hash, source_app, is_pinned, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8)
             ON CONFLICT(content_hash) DO UPDATE SET
                 created_at = excluded.created_at,
                 source_app = excluded.source_app;",
        )
        .unwrap();

        let mut stmt: *mut Sqlite3Stmt = std::ptr::null_mut();
        if sqlite3_prepare_v2(
            db,
            upsert_sql.as_ptr(),
            -1,
            &mut stmt,
            std::ptr::null_mut(),
        ) == SQLITE_OK
        {
            let c_kind = CString::new(kind).unwrap_or_default();
            let c_prev = CString::new(preview).unwrap_or_default();
            let c_full = CString::new(full_text).unwrap_or_default();
            let c_img = CString::new(image_path).unwrap_or_default();
            let c_hash = CString::new(content_hash).unwrap_or_default();
            let c_src = CString::new(source_app).unwrap_or_default();

            sqlite3_bind_text(stmt, 1, c_kind.as_ptr(), -1, SQLITE_TRANSIENT);
            sqlite3_bind_text(stmt, 2, c_prev.as_ptr(), -1, SQLITE_TRANSIENT);
            sqlite3_bind_text(stmt, 3, c_full.as_ptr(), -1, SQLITE_TRANSIENT);
            sqlite3_bind_text(stmt, 4, c_img.as_ptr(), -1, SQLITE_TRANSIENT);
            sqlite3_bind_int64(stmt, 5, byte_size);
            sqlite3_bind_text(stmt, 6, c_hash.as_ptr(), -1, SQLITE_TRANSIENT);
            sqlite3_bind_text(stmt, 7, c_src.as_ptr(), -1, SQLITE_TRANSIENT);
            sqlite3_bind_int64(stmt, 8, now);

            let _ = sqlite3_step(stmt);
            sqlite3_finalize(stmt);
        }

        // Enforce 1,000 unpinned item limit & delete stale image files from disk
        let prune_select_sql = CString::new(format!(
            "SELECT id, image_path FROM clipboard_items
             WHERE is_pinned = 0
             ORDER BY created_at DESC
             LIMIT -1 OFFSET {};",
            MAX_CLIPBOARD_ITEMS
        ))
        .unwrap();

        let mut p_stmt: *mut Sqlite3Stmt = std::ptr::null_mut();
        let mut ids_to_delete = Vec::new();
        if sqlite3_prepare_v2(
            db,
            prune_select_sql.as_ptr(),
            -1,
            &mut p_stmt,
            std::ptr::null_mut(),
        ) == SQLITE_OK
        {
            while sqlite3_step(p_stmt) == SQLITE_ROW {
                let old_id = sqlite3_column_int64(p_stmt, 0);
                let old_img = col_string(p_stmt, 1);
                if !old_img.is_empty() {
                    let _ = fs::remove_file(&old_img);
                }
                ids_to_delete.push(old_id);
            }
            sqlite3_finalize(p_stmt);
        }

        for old_id in ids_to_delete {
            if let Ok(del_sql) =
                CString::new(format!("DELETE FROM clipboard_items WHERE id = {};", old_id))
            {
                sqlite3_exec(
                    db,
                    del_sql.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
            }
        }
    }

    let seq = RECORD_SEQ.fetch_add(1, Ordering::Relaxed);
    if seq % 50 == 0 {
        let _ = prune_expired_clipboard_items();
    }
}

fn build_image_data_url(kind: &str, image_path: &str) -> String {
    if kind == "image" && !image_path.is_empty() {
        let p = std::path::Path::new(image_path);
        if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
            if p.exists() {
                format!("omni://localhost/clipboard_img/{}", fname)
            } else {
                String::new()
            }
        } else if let Ok(bytes) = fs::read(image_path) {
            format!("data:image/png;base64,{}", base64_encode(&bytes))
        } else {
            String::new()
        }
    } else {
        String::new()
    }
}

/// Fetch a single clipboard item (including its full `full_text` payload) directly by primary key `id`
/// without scanning or allocating all 1,000 rows in memory.
pub fn get_clipboard_item_by_id(id: i64) -> Option<ClipboardItem> {
    let mut conn_guard = db_conn_mutex().lock().unwrap();
    unsafe {
        let db = get_or_open_db(&mut conn_guard)?;
        let sql = CString::new(
            "SELECT id, kind, preview_text, full_text, image_path, byte_size, content_hash, source_app, is_pinned, created_at
             FROM clipboard_items
             WHERE id = ?1
             LIMIT 1;",
        )
        .ok()?;
        let mut stmt: *mut Sqlite3Stmt = std::ptr::null_mut();
        let mut found = None;
        if sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut()) == SQLITE_OK {
            sqlite3_bind_int64(stmt, 1, id);
            if sqlite3_step(stmt) == SQLITE_ROW {
                let row_id = sqlite3_column_int64(stmt, 0);
                let kind = col_string(stmt, 1);
                let preview_text = col_string(stmt, 2);
                let full_text = col_string(stmt, 3);
                let image_path = col_string(stmt, 4);
                let byte_size = sqlite3_column_int64(stmt, 5);
                let content_hash = col_string(stmt, 6);
                let source_app = col_string(stmt, 7);
                let is_pinned = sqlite3_column_int64(stmt, 8) != 0;
                let created_at = sqlite3_column_int64(stmt, 9);
                let image_data_url = build_image_data_url(&kind, &image_path);
                found = Some(ClipboardItem {
                    id: row_id,
                    kind,
                    preview_text,
                    full_text,
                    image_path,
                    image_data_url,
                    byte_size,
                    content_hash,
                    source_app,
                    is_pinned,
                    created_at,
                });
            }
            sqlite3_finalize(stmt);
        }
        found
    }
}

/// Query clipboard items with pagination (50 / 100 / 200 / 500 / 1000 per page).
/// When `query` is empty (standard 1.2s UI refresh), pushes `WHERE` + `LIMIT ? OFFSET ?` directly into SQLite
/// and omits `full_text` from memory, eliminating multi-megabyte full-table allocations on every poll.
pub fn query_clipboard_page(
    query: &str,
    filter_kind: &str,
    page: usize,
    page_size: usize,
) -> ClipboardPageResult {
    let mut conn_guard = db_conn_mutex().lock().unwrap();
    let per_page = if page_size == 0 {
        50
    } else {
        page_size.clamp(1, MAX_CLIPBOARD_ITEMS)
    };
    let current_page = page.max(1);
    let offset = (current_page - 1) * per_page;
    let q_lower = query.trim().to_lowercase();

    let where_clause = match filter_kind {
        "pinned" => "WHERE is_pinned = 1",
        "text" => "WHERE kind = 'text'",
        "image" => "WHERE kind = 'image'",
        _ => "",
    };

    let mut page_items = Vec::new();
    let mut total_matching = 0usize;

    unsafe {
        let Some(db) = get_or_open_db(&mut conn_guard) else {
            return ClipboardPageResult {
                items: page_items,
                page: current_page,
                page_size: per_page,
                total_matching: 0,
                total_pages: 1,
            };
        };

        if q_lower.is_empty() {
            if let Ok(cnt_sql) =
                CString::new(format!("SELECT COUNT(*) FROM clipboard_items {};", where_clause))
            {
                let mut cnt_stmt: *mut Sqlite3Stmt = std::ptr::null_mut();
                if sqlite3_prepare_v2(db, cnt_sql.as_ptr(), -1, &mut cnt_stmt, std::ptr::null_mut())
                    == SQLITE_OK
                {
                    if sqlite3_step(cnt_stmt) == SQLITE_ROW {
                        total_matching = sqlite3_column_int64(cnt_stmt, 0).max(0) as usize;
                    }
                    sqlite3_finalize(cnt_stmt);
                }
            }

            let total_pages = ((total_matching + per_page - 1) / per_page).max(1);
            let clamped_page = current_page.min(total_pages);
            let clamped_offset = (clamped_page - 1) * per_page;

            if let Ok(page_sql) = CString::new(format!(
                "SELECT id, kind, preview_text, image_path, byte_size, content_hash, source_app, is_pinned, created_at
                 FROM clipboard_items
                 {}
                 ORDER BY is_pinned DESC, created_at DESC
                 LIMIT ?1 OFFSET ?2;",
                where_clause
            )) {
                let mut stmt: *mut Sqlite3Stmt = std::ptr::null_mut();
                if sqlite3_prepare_v2(db, page_sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut())
                    == SQLITE_OK
                {
                    sqlite3_bind_int64(stmt, 1, per_page as i64);
                    sqlite3_bind_int64(stmt, 2, clamped_offset as i64);
                    while sqlite3_step(stmt) == SQLITE_ROW {
                        let id = sqlite3_column_int64(stmt, 0);
                        let kind = col_string(stmt, 1);
                        let preview_text = col_string(stmt, 2);
                        let image_path = col_string(stmt, 3);
                        let byte_size = sqlite3_column_int64(stmt, 4);
                        let content_hash = col_string(stmt, 5);
                        let source_app = col_string(stmt, 6);
                        let is_pinned = sqlite3_column_int64(stmt, 7) != 0;
                        let created_at = sqlite3_column_int64(stmt, 8);
                        let image_data_url = build_image_data_url(&kind, &image_path);

                        page_items.push(ClipboardItem {
                            id,
                            kind,
                            preview_text,
                            full_text: String::new(),
                            image_path,
                            image_data_url,
                            byte_size,
                            content_hash,
                            source_app,
                            is_pinned,
                            created_at,
                        });
                    }
                    sqlite3_finalize(stmt);
                }
            }

            return ClipboardPageResult {
                items: page_items,
                page: clamped_page,
                page_size: per_page,
                total_matching,
                total_pages,
            };
        }

        // Active Unicode case-insensitive search path (checks preview/source first before pulling large `full_text`)
        let sql = CString::new(format!(
            "SELECT id, kind, preview_text, full_text, image_path, byte_size, content_hash, source_app, is_pinned, created_at
             FROM clipboard_items
             {}
             ORDER BY is_pinned DESC, created_at DESC
             LIMIT 1000;",
            where_clause
        ))
        .unwrap();

        let mut stmt: *mut Sqlite3Stmt = std::ptr::null_mut();
        if sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut()) == SQLITE_OK {
            while sqlite3_step(stmt) == SQLITE_ROW {
                let preview_text = col_string(stmt, 2);
                let source_app = col_string(stmt, 7);
                let byte_size = sqlite3_column_int64(stmt, 5);
                let matched = preview_text.to_lowercase().contains(&q_lower)
                    || source_app.to_lowercase().contains(&q_lower)
                    || (byte_size > 280 && col_string(stmt, 3).to_lowercase().contains(&q_lower));
                if !matched {
                    continue;
                }

                let idx = total_matching;
                total_matching += 1;

                if idx >= offset && page_items.len() < per_page {
                    let id = sqlite3_column_int64(stmt, 0);
                    let kind = col_string(stmt, 1);
                    let image_path = col_string(stmt, 4);
                    let content_hash = col_string(stmt, 6);
                    let is_pinned = sqlite3_column_int64(stmt, 8) != 0;
                    let created_at = sqlite3_column_int64(stmt, 9);
                    let image_data_url = build_image_data_url(&kind, &image_path);

                    page_items.push(ClipboardItem {
                        id,
                        kind,
                        preview_text,
                        full_text: String::new(),
                        image_path,
                        image_data_url,
                        byte_size,
                        content_hash,
                        source_app,
                        is_pinned,
                        created_at,
                    });
                }
            }
            sqlite3_finalize(stmt);
        }
    }

    let total_pages = ((total_matching + per_page - 1) / per_page).max(1);
    ClipboardPageResult {
        items: page_items,
        page: current_page.min(total_pages),
        page_size: per_page,
        total_matching,
        total_pages,
    }
}

/// Query clipboard items (with search query, category filter, and limit up to 1,000).
pub fn query_clipboard_items(query: &str, filter_kind: &str, limit: usize) -> Vec<ClipboardItem> {
    let per_page = if limit == 0 { 50 } else { limit };
    query_clipboard_page(query, filter_kind, 1, per_page).items
}

pub fn toggle_pin_clipboard_item(id: i64) -> bool {
    let mut conn_guard = db_conn_mutex().lock().unwrap();
    unsafe {
        let Some(db) = get_or_open_db(&mut conn_guard) else {
            return false;
        };
        if let Ok(sql) = CString::new(format!(
            "UPDATE clipboard_items SET is_pinned = CASE WHEN is_pinned = 1 THEN 0 ELSE 1 END WHERE id = {};",
            id
        )) {
            sqlite3_exec(
                db,
                sql.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
    }
    true
}

pub fn delete_clipboard_item(id: i64) -> bool {
    let mut conn_guard = db_conn_mutex().lock().unwrap();
    unsafe {
        let Some(db) = get_or_open_db(&mut conn_guard) else {
            return false;
        };
        if let Ok(sel_sql) = CString::new(format!(
            "SELECT image_path FROM clipboard_items WHERE id = {};",
            id
        )) {
            let mut stmt: *mut Sqlite3Stmt = std::ptr::null_mut();
            if sqlite3_prepare_v2(db, sel_sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut())
                == SQLITE_OK
            {
                if sqlite3_step(stmt) == SQLITE_ROW {
                    let img = col_string(stmt, 0);
                    if !img.is_empty() {
                        let _ = fs::remove_file(&img);
                    }
                }
                sqlite3_finalize(stmt);
            }
        }
        if let Ok(sql) = CString::new(format!("DELETE FROM clipboard_items WHERE id = {};", id)) {
            sqlite3_exec(
                db,
                sql.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
    }
    true
}

pub fn clear_unpinned_clipboard_items() -> bool {
    let mut conn_guard = db_conn_mutex().lock().unwrap();
    unsafe {
        let Some(db) = get_or_open_db(&mut conn_guard) else {
            return false;
        };
        if let Ok(sel_sql) = CString::new(
            "SELECT image_path FROM clipboard_items WHERE is_pinned = 0 AND image_path != '';",
        ) {
            let mut stmt: *mut Sqlite3Stmt = std::ptr::null_mut();
            if sqlite3_prepare_v2(db, sel_sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut())
                == SQLITE_OK
            {
                while sqlite3_step(stmt) == SQLITE_ROW {
                    let img = col_string(stmt, 0);
                    if !img.is_empty() {
                        let _ = fs::remove_file(&img);
                    }
                }
                sqlite3_finalize(stmt);
            }
        }
        if let Ok(sql) = CString::new("DELETE FROM clipboard_items WHERE is_pinned = 0;") {
            sqlite3_exec(
                db,
                sql.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
    }
    true
}

pub fn get_clipboard_stats() -> ClipboardStats {
    let mut conn_guard = db_conn_mutex().lock().unwrap();
    let mut total_items = 0usize;
    let mut pinned_items = 0usize;
    let mut image_items = 0usize;
    let mut disk_usage_bytes = 0u64;

    unsafe {
        if let Some(db) = get_or_open_db(&mut conn_guard) {
            if let Ok(sql) = CString::new(
                "SELECT COUNT(*),
                        SUM(CASE WHEN is_pinned = 1 THEN 1 ELSE 0 END),
                        SUM(CASE WHEN kind = 'image' THEN 1 ELSE 0 END),
                        SUM(CASE WHEN kind = 'image' THEN byte_size ELSE 0 END)
                 FROM clipboard_items;",
            ) {
                let mut stmt: *mut Sqlite3Stmt = std::ptr::null_mut();
                if sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut())
                    == SQLITE_OK
                {
                    if sqlite3_step(stmt) == SQLITE_ROW {
                        total_items = sqlite3_column_int64(stmt, 0) as usize;
                        pinned_items = sqlite3_column_int64(stmt, 1) as usize;
                        image_items = sqlite3_column_int64(stmt, 2) as usize;
                        disk_usage_bytes = sqlite3_column_int64(stmt, 3).max(0) as u64;
                    }
                    sqlite3_finalize(stmt);
                }
            }
        }
    }

    ClipboardStats {
        enabled: is_clipboard_enabled(),
        total_items,
        pinned_items,
        image_items,
        max_capacity: MAX_CLIPBOARD_ITEMS,
        disk_usage_bytes,
        polling_interval_ms: 250,
    }
}


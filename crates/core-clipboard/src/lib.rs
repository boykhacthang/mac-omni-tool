//! `core-clipboard`: Zero-leak 250ms `NSPasteboard` watcher, 1,000-item SQLite WAL ring-buffer,
//! image deduplication, Base64 codec, and simulated `Cmd+V` pasting.

pub mod codec;
pub mod ffi;
pub mod models;
pub mod pasteboard;
pub mod storage;

pub use codec::{base64_encode, decode_base64_png, fnv1a_hash, now_unix_ms};
pub use models::{
    default_clipboard_excluded_apps, ClipboardItem, ClipboardPageResult, ClipboardSettings,
    ClipboardStats, MAX_CLIPBOARD_ITEMS,
};
pub use pasteboard::{
    activate_clipboard_item, copy_png_bytes_to_clipboard, copy_text_to_clipboard,
    poll_pasteboard_once, resolve_save_dir, save_png_bytes_to_file,
    set_pasteboard_capture_suppressed, start_clipboard_watcher, strip_pasteboard_to_plain_text,
};
pub use storage::{
    app_data_dir, clear_unpinned_clipboard_items, db_path, delete_clipboard_item,
    get_clipboard_item_by_id, get_clipboard_settings, get_clipboard_stats, images_dir,
    is_app_excluded_from_clipboard, is_clipboard_enabled, prune_expired_clipboard_items,
    prune_expired_clipboard_items_before, query_clipboard_items, query_clipboard_page,
    record_clipboard_entry, reset_clipboard_excluded_apps, set_clipboard_enabled,
    toggle_pin_clipboard_item, update_clipboard_settings,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fnv1a_hash_deterministic() {
        let h1 = fnv1a_hash(b"hello world");
        let h2 = fnv1a_hash(b"hello world");
        let h3 = fnv1a_hash(b"hello world!");
        assert_eq!(h1.len(), 16);
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);
    }

    #[test]
    fn test_base64_encode_and_decode_roundtrip() {
        let raw = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4, 5];
        let encoded = base64_encode(&raw);
        let data_url = format!("data:image/png;base64,{}", encoded);
        let decoded = decode_base64_png(&data_url).expect("Should decode valid base64 PNG");
        assert_eq!(decoded, raw);
    }

    #[test]
    fn test_decode_base64_invalid_errors() {
        assert!(decode_base64_png("").is_err());
        assert!(decode_base64_png("data:image/png;base64,@@@invalid@@@").is_err());
    }

    #[test]
    fn test_save_png_bytes_to_file_creates_valid_file() {
        let dummy_png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
        let res = save_png_bytes_to_file(&dummy_png, None, false).expect("save_png_bytes_to_file should succeed");
        assert!(res.is_some());
        let path_str = res.unwrap();
        let path = std::path::Path::new(&path_str);
        assert!(path.exists());
        let _ = std::fs::remove_file(path); // clean up test file
    }

    #[test]
    fn test_clipboard_sqlite_crud_and_pagination() {
        let unique_hash = format!("unit_test_hash_{}", now_unix_ms());
        record_clipboard_entry(
            "text",
            "Nội dung kiểm thử Unit Test Clipboard",
            "",
            37,
            &unique_hash,
            "UnitTest",
        );

        let page = query_clipboard_page("Kiểm thử Unit Test", "text", 1, 50);
        assert!(page.total_matching >= 1);
        let found = page
            .items
            .iter()
            .find(|i| i.content_hash == unique_hash)
            .expect("Inserted item should be found");

        // Toggle pin on -> off
        assert!(!found.is_pinned);
        assert!(toggle_pin_clipboard_item(found.id));
        let pinned_page = query_clipboard_page("", "pinned", 1, 50);
        assert!(pinned_page.items.iter().any(|i| i.id == found.id));

        // Clean up test entry
        assert!(delete_clipboard_item(found.id));
    }

    #[test]
    fn test_clipboard_page_omits_full_text_and_fetches_by_id() {
        let unique_hash = format!("unit_test_memopt_{}", now_unix_ms());
        let long_payload = format!("{} — TAIL_TOKEN_MEM_OPT_ĐẶC_BIỆT", "A".repeat(340));
        record_clipboard_entry(
            "text",
            &long_payload,
            "",
            long_payload.len() as i64,
            &unique_hash,
            "UnitTest",
        );

        // 1. Empty-query paginated poll must NOT allocate `full_text`
        let fast_page = query_clipboard_page("", "text", 1, 50);
        let listed = fast_page
            .items
            .iter()
            .find(|i| i.content_hash == unique_hash)
            .expect("Long item must appear in fast SQLite paginated query");
        assert!(
            listed.full_text.is_empty(),
            "Paginated UI poll must omit full_text from memory"
        );
        assert_eq!(listed.preview_text.chars().count(), 280);

        // 2. Unicode case-insensitive search beyond char 280 must still match
        let search_page = query_clipboard_page("tail_token_mem_opt_đặc_biệt", "text", 1, 50);
        assert!(search_page.items.iter().any(|i| i.id == listed.id));

        // 3. Direct primary-key lookup fetches complete `full_text` for Copy/Paste
        let fetched = get_clipboard_item_by_id(listed.id).expect("get_clipboard_item_by_id should find row");
        assert_eq!(fetched.full_text, long_payload);

        assert!(delete_clipboard_item(listed.id));
    }

    #[test]
    fn test_clipboard_excluded_apps_and_retention_pruning() {
        assert!(is_app_excluded_from_clipboard("com.1password.1password"));
        assert!(is_app_excluded_from_clipboard("COM.BITWARDEN.DESKTOP"));
        assert!(!is_app_excluded_from_clipboard("com.google.Chrome"));

        let h = format!("unit_test_prune_{}", now_unix_ms());
        record_clipboard_entry("text", "Old temp clipboard item", "", 23, &h, "UnitTest");
        // Prune with cutoff slightly in the future -> item is unpinned and older than cutoff
        let deleted = prune_expired_clipboard_items_before(now_unix_ms() + 60_000);
        assert!(deleted >= 1);
    }
}

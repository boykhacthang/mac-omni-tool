//! Offline region text translation powered by Apple `Translation.framework` (macOS 26+)
//! with automatic language detection (`NaturalLanguage.framework`) and optional GGUF add-on fallback for older macOS.

use crate::ocr::{recognize_text_blocks_from_png, OcrTextBlock};
use serde::{Deserialize, Serialize};
use std::ffi::{c_char, CStr, CString};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

const ADDON_MODEL_FILENAME: &str = "hy-mt-1.8b-q4.gguf";
const ADDON_MODEL_URL: &str =
    "https://huggingface.co/mradermacher/HY-MT1.5-1.8B-GGUF/resolve/main/HY-MT1.5-1.8B.Q4_K_M.gguf";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TranslationCapabilityKind {
    ReadyOffline,
    NeedsAppleLanguagePack,
    UnsupportedOsAddonReady,
    UnsupportedOsNeedsAddon,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslationCapabilityStatus {
    pub kind: TranslationCapabilityKind,
    pub macos_major: i32,
    pub target_lang: String,
    #[serde(default)]
    pub installed_sources: Vec<String>,
    pub addon_model_installed: bool,
    pub addon_cli_available: bool,
    pub addon_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslatedBlock {
    pub original: String,
    pub translated: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveTranslationResult {
    pub source_lang: String,
    pub target_lang: String,
    pub engine: String,
    pub blocks: Vec<TranslatedBlock>,
    pub full_original: String,
    pub full_translated: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TranslationFailure {
    OcrFailed(String),
    NeedsAppleLanguagePack {
        source_lang: String,
        target_lang: String,
    },
    UnsupportedMacOs {
        macos_major: i32,
        detail: String,
    },
    RuntimeError(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AddonDownloadProgress {
    pub downloading: bool,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub status_message: String,
    pub done: bool,
    pub error: Option<String>,
}

static ADDON_PROGRESS: OnceLock<Mutex<AddonDownloadProgress>> = OnceLock::new();
static ADDON_CANCEL_FLAG: AtomicBool = AtomicBool::new(false);

fn addon_progress_lock() -> &'static Mutex<AddonDownloadProgress> {
    ADDON_PROGRESS.get_or_init(|| Mutex::new(AddonDownloadProgress::default()))
}

#[cfg(has_apple_translation_bridge)]
mod bridge {
    use std::ffi::c_char;
    extern "C" {
        pub fn omni_swift_free_str(ptr: *mut c_char);
        pub fn omni_swift_macos_major_version() -> i32;
        pub fn omni_swift_translation_capability(target_ptr: *const c_char) -> i32;
        pub fn omni_swift_translation_capability_detail(target_ptr: *const c_char) -> *mut c_char;
        pub fn omni_swift_clear_translation_cache();
        pub fn omni_swift_detect_lang(text_ptr: *const c_char) -> *mut c_char;
        pub fn omni_swift_translate_stream(
            source_ptr: *const c_char,
            target_ptr: *const c_char,
            json_lines_ptr: *const c_char,
            on_line: Option<
                extern "C" fn(i32, *const c_char, *mut std::ffi::c_void) -> i32,
            >,
            user_ctx: *mut std::ffi::c_void,
        ) -> *mut c_char;
    }
}

unsafe fn take_swift_string(ptr: *mut c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    #[cfg(has_apple_translation_bridge)]
    bridge::omni_swift_free_str(ptr);
    Some(s)
}

#[derive(Deserialize)]
struct SwiftBatchResp {
    ok: bool,
    #[serde(default)]
    code: String,
    #[serde(default)]
    error: String,
    #[serde(default)]
    translations: Vec<String>,
}

/// Human-friendly label for BCP-47 / ISO 639-1 language code.
pub fn language_display_name(code: &str) -> &'static str {
    match normalize_lang_code(code).as_str() {
        "vi" => "Tiếng Việt",
        "en" => "English",
        "ja" => "日本語",
        "zh-Hans" => "中文 (简体)",
        "zh-Hant" => "中文 (繁體)",
        "ko" => "한국어",
        "fr" => "Français",
        "de" => "Deutsch",
        "es" => "Español",
        _ => "Auto",
    }
}

#[derive(Deserialize)]
struct SwiftCapabilityResp {
    code: i32,
    #[serde(default)]
    installed_sources: Vec<String>,
}

/// Clear Swift-side cached resolved language pairs and `TranslationSession` instances.
pub fn clear_translation_cache() {
    #[cfg(has_apple_translation_bridge)]
    unsafe {
        bridge::omni_swift_clear_translation_cache();
    }
}

pub fn normalize_lang_code(code: &str) -> String {
    let low = code.trim().replace('_', "-").to_ascii_lowercase();
    if low.starts_with("vi") {
        "vi".to_string()
    } else if low.starts_with("ja") {
        "ja".to_string()
    } else if low.starts_with("zh") {
        if low.contains("hant") || low.contains("tw") || low.contains("hk") || low.contains("mo") {
            "zh-Hant".to_string()
        } else {
            "zh-Hans".to_string()
        }
    } else if low.starts_with("ko") {
        "ko".to_string()
    } else if low.starts_with("en") || low.is_empty() {
        "en".to_string()
    } else {
        low.split('-').next().unwrap_or("en").to_string()
    }
}

pub fn addon_directory() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("MacOmniTool")
        .join("translate-addon")
}

pub fn addon_model_path() -> PathBuf {
    addon_directory().join(ADDON_MODEL_FILENAME)
}

fn find_llama_cli() -> Option<String> {
    for candidate in [
        "/opt/homebrew/bin/llama-cli",
        "/usr/local/bin/llama-cli",
        "/opt/homebrew/bin/llama-completion",
        "/usr/local/bin/llama-completion",
        "llama-cli",
    ] {
        if std::path::Path::new(candidate).exists() {
            return Some(candidate.to_string());
        }
        if candidate == "llama-cli" {
            if let Ok(out) = Command::new("which").arg("llama-cli").output() {
                if out.status.success() {
                    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !p.is_empty() {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

/// Detect dominant ISO 639-1 language code (`"en"`, `"ja"`, `"vi"`, `"zh"`, `"ko"`, ...) for `text`.
pub fn detect_text_language(text: &str) -> String {
    #[cfg(has_apple_translation_bridge)]
    unsafe {
        if let Ok(c_text) = CString::new(text) {
            if let Some(code) = take_swift_string(bridge::omni_swift_detect_lang(c_text.as_ptr())) {
                return normalize_lang_code(&code);
            }
        }
    }
    // Pure Rust fallback if compiled without Swift bridge
    for ch in text.to_lowercase().chars() {
        let u = ch as u32;
        if (0x3040..=0x30FF).contains(&u) {
            return "ja".to_string();
        }
        if (0xAC00..=0xD7AF).contains(&u) {
            return "ko".to_string();
        }
        if "ăâđêôơưáàảãạắằẳẵặấầẩẫậéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵ"
            .contains(ch)
        {
            return "vi".to_string();
        }
    }
    if text
        .chars()
        .any(|c| matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF))
    {
        return "zh-Hans".to_string();
    }
    "en".to_string()
}

/// Query OS Apple Translation availability and optional offline GGUF add-on status.
pub fn get_translation_capability(target_lang: &str) -> TranslationCapabilityStatus {
    let target = normalize_lang_code(target_lang);
    let addon_dir_path = addon_directory();
    let addon_model_installed = addon_model_path()
        .metadata()
        .map(|m| m.len() > 50_000_000)
        .unwrap_or(false);
    let addon_cli_available = find_llama_cli().is_some();

    #[cfg(has_apple_translation_bridge)]
    let (macos_major, raw_cap, installed_sources) = unsafe {
        let major = bridge::omni_swift_macos_major_version();
        let c_tgt = CString::new(target.as_str()).unwrap_or_else(|_| CString::new("vi").unwrap());
        let detail_opt = take_swift_string(bridge::omni_swift_translation_capability_detail(
            c_tgt.as_ptr(),
        ));
        if let Some(parsed) = detail_opt
            .as_deref()
            .and_then(|raw| serde_json::from_str::<SwiftCapabilityResp>(raw).ok())
        {
            (major, parsed.code, parsed.installed_sources)
        } else {
            let cap = bridge::omni_swift_translation_capability(c_tgt.as_ptr());
            (major, cap, Vec::new())
        }
    };
    #[cfg(not(has_apple_translation_bridge))]
    let (macos_major, raw_cap, installed_sources) = (0i32, 0i32, Vec::new());

    let kind = match raw_cap {
        2 => TranslationCapabilityKind::ReadyOffline,
        1 => TranslationCapabilityKind::NeedsAppleLanguagePack,
        _ => {
            if addon_model_installed && addon_cli_available {
                TranslationCapabilityKind::UnsupportedOsAddonReady
            } else {
                TranslationCapabilityKind::UnsupportedOsNeedsAddon
            }
        }
    };

    TranslationCapabilityStatus {
        kind,
        macos_major,
        target_lang: target,
        installed_sources,
        addon_model_installed,
        addon_cli_available,
        addon_dir: addon_dir_path.to_string_lossy().into_owned(),
    }
}

/// Open macOS System Settings -> General -> Language & Region (where Translation Languages live).
pub fn open_macos_translation_language_settings() {
    clear_translation_cache();
    let _ = Command::new("open")
        .arg("x-apple.systempreferences:com.apple.Localization-Settings.extension")
        .spawn();
}

pub fn get_translation_addon_download_progress() -> AddonDownloadProgress {
    addon_progress_lock().lock().unwrap().clone()
}

pub fn cancel_translation_addon_download() {
    ADDON_CANCEL_FLAG.store(true, Ordering::SeqCst);
}

pub fn remove_translation_addon() -> Result<(), String> {
    cancel_translation_addon_download();
    let dir = addon_directory();
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("Không thể xóa add-on dịch: {}", e))?;
    }
    let mut g = addon_progress_lock().lock().unwrap();
    *g = AddonDownloadProgress::default();
    Ok(())
}

/// Start async background download of optional quantized `HY-MT1.5-1.8B` GGUF add-on (~1.1 GB) for older macOS (< 26).
pub fn start_translation_addon_download() {
    {
        let mut g = addon_progress_lock().lock().unwrap();
        if g.downloading {
            return;
        }
        ADDON_CANCEL_FLAG.store(false, Ordering::SeqCst);
        *g = AddonDownloadProgress {
            downloading: true,
            bytes_downloaded: 0,
            total_bytes: 1_130_000_000,
            status_message: "Đang kết nối tải gói HY-MT1.5-1.8B (Q4_K_M)...".to_string(),
            done: false,
            error: None,
        };
    }

    std::thread::spawn(|| {
        let dir = addon_directory();
        if let Err(e) = fs::create_dir_all(&dir) {
            let mut g = addon_progress_lock().lock().unwrap();
            g.downloading = false;
            g.error = Some(format!("Không tạo được thư mục add-on: {}", e));
            return;
        }

        let part_path = dir.join(format!("{}.part", ADDON_MODEL_FILENAME));
        let final_path = addon_model_path();
        let _ = fs::remove_file(&part_path);

        let child = Command::new("curl")
            .args(["-fSL", "--connect-timeout", "15", "-o"])
            .arg(&part_path)
            .arg(ADDON_MODEL_URL)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn();

        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                let mut g = addon_progress_lock().lock().unwrap();
                g.downloading = false;
                g.error = Some(format!("Không chạy được curl: {}", e));
                return;
            }
        };

        loop {
            if ADDON_CANCEL_FLAG.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(&part_path);
                let mut g = addon_progress_lock().lock().unwrap();
                g.downloading = false;
                g.done = false;
                g.status_message = "Đã hủy tải gói dịch offline.".to_string();
                g.error = None;
                return;
            }

            if let Ok(meta) = fs::metadata(&part_path) {
                let bytes = meta.len();
                let mut g = addon_progress_lock().lock().unwrap();
                g.bytes_downloaded = bytes;
                g.status_message = format!(
                    "Đang tải model dịch: {:.1} MB / ~1.1 GB",
                    (bytes as f64) / (1024.0 * 1024.0)
                );
            }

            match child.try_wait() {
                Ok(Some(status)) => {
                    if status.success() {
                        if let Err(e) = fs::rename(&part_path, &final_path) {
                            let mut g = addon_progress_lock().lock().unwrap();
                            g.downloading = false;
                            g.error = Some(format!("Lỗi lưu model: {}", e));
                            return;
                        }
                        let size = fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
                        let mut g = addon_progress_lock().lock().unwrap();
                        g.downloading = false;
                        g.done = true;
                        g.bytes_downloaded = size;
                        g.total_bytes = size;
                        g.status_message = if find_llama_cli().is_some() {
                            "Đã tải xong gói dịch Offline (~1.1 GB) và sẵn sàng sử dụng.".to_string()
                        } else {
                            "Đã tải model (~1.1 GB). Hãy chạy `brew install llama.cpp` để kích hoạt runtime."
                                .to_string()
                        };
                        g.error = None;
                    } else {
                        let _ = fs::remove_file(&part_path);
                        let mut g = addon_progress_lock().lock().unwrap();
                        g.downloading = false;
                        g.error = Some(format!("Tải thất bại (exit {})", status));
                    }
                    return;
                }
                Ok(None) => {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                Err(e) => {
                    let _ = fs::remove_file(&part_path);
                    let mut g = addon_progress_lock().lock().unwrap();
                    g.downloading = false;
                    g.error = Some(format!("Lỗi tiến trình curl: {}", e));
                    return;
                }
            }
        }
    });
}

fn translate_lines_via_addon(
    source_lang: &str,
    target_lang: &str,
    lines: &[String],
) -> Result<Vec<String>, String> {
    let model = addon_model_path();
    if !model.exists() {
        return Err("Chưa tải gói dịch Offline (~1.1 GB).".to_string());
    }
    let Some(cli) = find_llama_cli() else {
        return Err("Thiếu `llama-cli` (`brew install llama.cpp`).".to_string());
    };
    let prompt = format!(
        "Translate each numbered line from {} into natural {}. Return ONLY the translated lines in order, one per line without explanations:\n{}",
        language_display_name(source_lang),
        language_display_name(target_lang),
        lines.join("\n")
    );
    let out = Command::new(cli)
        .args(["-m"])
        .arg(&model)
        .args(["-n", "512", "--temp", "0.1", "-p", &prompt])
        .output()
        .map_err(|e| format!("Không chạy được llama-cli: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let resp_lines: Vec<String> = raw
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if resp_lines.len() == lines.len() {
        Ok(resp_lines)
    } else {
        // Map full output onto single/multiple slots cleanly if line counts diverged
        let mut out_vec = vec![String::new(); lines.len()];
        if let Some(first) = out_vec.first_mut() {
            *first = raw;
        }
        Ok(out_vec)
    }
}

fn ends_sentence_or_header(text: &str) -> bool {
    let t = text.trim_end();
    t.ends_with('.')
        || t.ends_with('!')
        || t.ends_with('?')
        || t.ends_with('。')
        || t.ends_with('！')
        || t.ends_with('？')
        || t.ends_with(':')
        || t.ends_with('：')
        || t.ends_with(';')
}

fn starts_list_item(text: &str) -> bool {
    let t = text.trim_start();
    if t.starts_with('•')
        || t.starts_with('-')
        || t.starts_with('*')
        || t.starts_with('▪')
        || t.starts_with('–')
        || t.starts_with('·')
    {
        return true;
    }
    let mut digits = 0usize;
    for ch in t.chars() {
        if ch.is_ascii_digit() {
            digits += 1;
        } else if digits > 0 && (ch == '.' || ch == ')') {
            return true;
        } else {
            break;
        }
    }
    false
}

/// Conservatively merge genuine wrapped sentence continuations (never merging distinct sentences ending
/// with punctuation, headers ending with `:`, or bullet/list items).
pub fn merge_wrapped_sentences(
    mut blocks: Vec<OcrTextBlock>,
    source_lang: &str,
) -> Vec<OcrTextBlock> {
    if blocks.len() <= 1 {
        return blocks;
    }

    blocks.sort_by(|a, b| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });

    struct Para {
        block: OcrTextBlock,
        last_line_text: String,
        last_line_y: f32,
        last_line_h: f32,
    }

    let joiner = if matches!(source_lang, "ja" | "zh" | "zh-Hans" | "zh-Hant") {
        ""
    } else {
        " "
    };

    let mut paras: Vec<Para> = Vec::with_capacity(blocks.len());
    for line in blocks {
        let mut target_idx = None;
        if !starts_list_item(&line.text) {
            for (idx, p) in paras.iter().enumerate().rev() {
                if ends_sentence_or_header(&p.last_line_text) {
                    continue;
                }
                let min_h = p.last_line_h.min(line.h).max(0.005);
                let max_h = p.last_line_h.max(line.h);
                let h_ratio = max_h / min_h;
                let avg_h = (p.last_line_h + line.h) * 0.5;
                let last_bot = p.last_line_y + p.last_line_h;
                let v_gap = line.y - last_bot;

                let p_right = p.block.x + p.block.w;
                let l_right = line.x + line.w;
                let x_overlap = p_right.min(l_right) - p.block.x.max(line.x);
                let min_w = p.block.w.min(line.w).max(0.01);
                let col_aligned = (line.x - p.block.x).abs() <= 0.08 || x_overlap >= 0.50 * min_w;
                let is_below_last = line.y >= p.last_line_y + p.last_line_h * 0.45;

                if h_ratio <= 1.35
                    && is_below_last
                    && col_aligned
                    && v_gap >= -0.30 * avg_h
                    && v_gap <= 0.75 * avg_h.max(0.015)
                {
                    target_idx = Some(idx);
                    break;
                }
            }
        }

        if let Some(idx) = target_idx {
            let p = &mut paras[idx];
            let min_x = p.block.x.min(line.x);
            let min_y = p.block.y.min(line.y);
            let max_x = (p.block.x + p.block.w).max(line.x + line.w);
            let max_y = (p.block.y + p.block.h).max(line.y + line.h);
            p.block.text = format!("{}{}{}", p.block.text.trim_end(), joiner, line.text.trim_start());
            p.block.x = min_x;
            p.block.y = min_y;
            p.block.w = (max_x - min_x).max(0.01);
            p.block.h = (max_y - min_y).max(0.01);
            p.last_line_text = line.text;
            p.last_line_y = line.y;
            p.last_line_h = line.h;
        } else {
            paras.push(Para {
                last_line_text: line.text.clone(),
                last_line_y: line.y,
                last_line_h: line.h,
                block: line,
            });
        }
    }

    paras.into_iter().map(|p| p.block).collect()
}

/// Returns `true` when a line should pass through unchanged without spending `translationd` time
/// (timestamps, pure numbers/symbols, URLs/emails/paths, short numeric IDs like `No.17:`, or
/// short non-source-script labels inside CJK regions such as sender names).
pub fn should_skip_translation(text: &str, source_lang: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return true;
    }

    if !trimmed.chars().any(|c| c.is_alphabetic()) {
        return true;
    }

    if !trimmed.chars().any(|c| c.is_whitespace()) {
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("www.")
            || trimmed.starts_with("~/")
            || (trimmed.starts_with('/') && trimmed.len() > 1)
        {
            return true;
        }
        if let Some(at_pos) = trimmed.find('@') {
            if at_pos > 0 && trimmed[at_pos + 1..].contains('.') {
                return true;
            }
        }
    }

    let has_digit = trimmed.chars().any(|c| c.is_ascii_digit());
    let total_alpha = trimmed.chars().filter(|c| c.is_alphabetic()).count();
    let has_non_ascii_alpha = trimmed.chars().any(|c| c.is_alphabetic() && !c.is_ascii());
    if has_digit && total_alpha <= 2 && !has_non_ascii_alpha {
        return true;
    }

    if matches!(source_lang, "ja" | "zh" | "zh-Hans" | "zh-Hant" | "ko") {
        let has_source_script = trimmed.chars().any(|c| {
            let v = c as u32;
            match source_lang {
                "ja" => {
                    (0x3040..=0x30FF).contains(&v)
                        || (0x31F0..=0x31FF).contains(&v)
                        || (0x4E00..=0x9FFF).contains(&v)
                        || (0x3400..=0x4DBF).contains(&v)
                }
                "zh" | "zh-Hans" | "zh-Hant" => {
                    (0x4E00..=0x9FFF).contains(&v) || (0x3400..=0x4DBF).contains(&v)
                }
                "ko" => (0xAC00..=0xD7AF).contains(&v) || (0x1100..=0x11FF).contains(&v),
                _ => true,
            }
        });
        if !has_source_script && trimmed.split_whitespace().count() <= 4 {
            return true;
        }
    }

    false
}

/// Returns `true` when automatic translation on region capture should proceed for `blocks`.
/// Returns `false` when there are no blocks, when the detected source language already matches
/// `target_lang` (e.g. Vietnamese -> Vietnamese), or when every block is non-translatable
/// (pure numbers, timestamps, URLs, etc.).
pub fn should_auto_translate_blocks(blocks: &[OcrTextBlock], target_lang: &str) -> bool {
    if blocks.is_empty() {
        return false;
    }
    let joined = blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let source_lang = detect_text_language(&joined);
    let target = normalize_lang_code(target_lang);
    if source_lang == target {
        return false;
    }
    blocks
        .iter()
        .any(|b| !should_skip_translation(&b.text, &source_lang))
}

fn build_partial_result(
    blocks: &[OcrTextBlock],
    translated_slots: &[Option<String>],
    source_lang: &str,
    target_lang: &str,
    engine: &str,
    full_original: &str,
) -> LiveTranslationResult {
    let mut partial_blocks = Vec::with_capacity(blocks.len());
    for (b, slot) in blocks.iter().zip(translated_slots.iter()) {
        if let Some(tr) = slot {
            partial_blocks.push(TranslatedBlock {
                original: b.text.clone(),
                translated: tr.clone(),
                x: b.x,
                y: b.y,
                w: b.w,
                h: b.h,
            });
        }
    }
    let full_translated = partial_blocks
        .iter()
        .map(|b| b.translated.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    LiveTranslationResult {
        source_lang: source_lang.to_string(),
        target_lang: target_lang.to_string(),
        engine: engine.to_string(),
        blocks: partial_blocks,
        full_original: full_original.to_string(),
        full_translated,
    }
}

/// Translate OCR blocks via per-line Apple `TranslationSession.translate(batch:)` streaming
/// with pass-through skipping for non-translatable tokens/labels (and GGUF chunk fallback on older macOS).
pub fn translate_blocks_chunked<C, F>(
    raw_blocks: Vec<OcrTextBlock>,
    target_lang: &str,
    merge_sentences: bool,
    chunk_size: usize,
    is_cancelled: C,
    mut on_progress: F,
) -> Result<LiveTranslationResult, TranslationFailure>
where
    C: Fn() -> bool,
    F: FnMut(LiveTranslationResult, usize, usize),
{
    let raw_joined = raw_blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let source_lang = detect_text_language(&raw_joined);
    let blocks = if merge_sentences {
        merge_wrapped_sentences(raw_blocks, &source_lang)
    } else {
        raw_blocks
    };
    let full_original = blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let target = normalize_lang_code(target_lang);
    let total = blocks.len();

    if source_lang == target || total == 0 {
        let translated_blocks: Vec<TranslatedBlock> = blocks
            .into_iter()
            .map(|b| TranslatedBlock {
                translated: b.text.clone(),
                original: b.text,
                x: b.x,
                y: b.y,
                w: b.w,
                h: b.h,
            })
            .collect();
        let res = LiveTranslationResult {
            source_lang,
            target_lang: target,
            engine: "direct".to_string(),
            full_translated: full_original.clone(),
            full_original,
            blocks: translated_blocks,
        };
        on_progress(res.clone(), total, total);
        return Ok(res);
    }

    let mut translated_slots: Vec<Option<String>> = vec![None; total];
    let mut unique_lines: Vec<String> = Vec::with_capacity(total);
    let mut unique_groups: Vec<Vec<usize>> = Vec::with_capacity(total);
    let mut dedup_map: std::collections::HashMap<String, usize> =
        std::collections::HashMap::with_capacity(total);
    let mut done_count = 0usize;

    for (idx, b) in blocks.iter().enumerate() {
        if should_skip_translation(&b.text, &source_lang) {
            translated_slots[idx] = Some(b.text.clone());
            done_count += 1;
        } else {
            let key = b.text.trim().to_string();
            if let Some(&uid) = dedup_map.get(&key) {
                unique_groups[uid].push(idx);
            } else {
                let uid = unique_lines.len();
                dedup_map.insert(key, uid);
                unique_lines.push(b.text.clone());
                unique_groups.push(vec![idx]);
            }
        }
    }

    if unique_lines.is_empty() {
        let res = build_partial_result(
            &blocks,
            &translated_slots,
            &source_lang,
            &target,
            "direct",
            &full_original,
        );
        on_progress(res.clone(), total, total);
        return Ok(res);
    }

    let init_engine = if cfg!(has_apple_translation_bridge) {
        "apple_translation"
    } else {
        "addon_gguf"
    };
    let initial_partial = build_partial_result(
        &blocks,
        &translated_slots,
        &source_lang,
        &target,
        init_engine,
        &full_original,
    );
    on_progress(initial_partial, done_count, total);

    #[cfg(has_apple_translation_bridge)]
    {
        let engine = "apple_translation".to_string();
        let json_lines = serde_json::to_string(&unique_lines)
            .map_err(|e| TranslationFailure::RuntimeError(e.to_string()))?;

        struct StreamCtx<'a, C: Fn() -> bool, F: FnMut(LiveTranslationResult, usize, usize)> {
            blocks: &'a [OcrTextBlock],
            unique_groups: &'a [Vec<usize>],
            translated_slots: &'a mut [Option<String>],
            done_count: &'a mut usize,
            total: usize,
            source_lang: &'a str,
            target_lang: &'a str,
            engine: &'a str,
            full_original: &'a str,
            is_cancelled: &'a C,
            on_progress: &'a mut F,
        }

        extern "C" fn on_stream_line<C, F>(
            batch_idx: i32,
            text_ptr: *const c_char,
            raw_ctx: *mut std::ffi::c_void,
        ) -> i32
        where
            C: Fn() -> bool,
            F: FnMut(LiveTranslationResult, usize, usize),
        {
            if raw_ctx.is_null() {
                return 1;
            }
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let ctx = unsafe { &mut *(raw_ctx as *mut StreamCtx<'_, C, F>) };
                if (ctx.is_cancelled)() {
                    return 0;
                }
                let Ok(bidx) = usize::try_from(batch_idx) else {
                    return 1;
                };
                let Some(orig_group) = ctx.unique_groups.get(bidx) else {
                    return 1;
                };
                let tr_text = if text_ptr.is_null() {
                    String::new()
                } else {
                    unsafe { CStr::from_ptr(text_ptr) }
                        .to_string_lossy()
                        .into_owned()
                };
                for &orig_idx in orig_group {
                    if ctx.translated_slots[orig_idx].is_none() {
                        *ctx.done_count += 1;
                    }
                    ctx.translated_slots[orig_idx] = Some(tr_text.clone());
                }
                let partial = build_partial_result(
                    ctx.blocks,
                    ctx.translated_slots,
                    ctx.source_lang,
                    ctx.target_lang,
                    ctx.engine,
                    ctx.full_original,
                );
                (ctx.on_progress)(partial, *ctx.done_count, ctx.total);
                1
            }));
            res.unwrap_or(0)
        }

        let mut ctx = StreamCtx {
            blocks: &blocks,
            unique_groups: &unique_groups,
            translated_slots: &mut translated_slots,
            done_count: &mut done_count,
            total,
            source_lang: &source_lang,
            target_lang: &target,
            engine: &engine,
            full_original: &full_original,
            is_cancelled: &is_cancelled,
            on_progress: &mut on_progress,
        };

        let swift_raw = unsafe {
            let c_src = CString::new(source_lang.as_str())
                .map_err(|e| TranslationFailure::RuntimeError(e.to_string()))?;
            let c_tgt = CString::new(target.as_str())
                .map_err(|e| TranslationFailure::RuntimeError(e.to_string()))?;
            let c_lines = CString::new(json_lines.as_str())
                .map_err(|e| TranslationFailure::RuntimeError(e.to_string()))?;
            take_swift_string(bridge::omni_swift_translate_stream(
                c_src.as_ptr(),
                c_tgt.as_ptr(),
                c_lines.as_ptr(),
                Some(on_stream_line::<C, F>),
                (&mut ctx as *mut StreamCtx<'_, C, F>).cast(),
            ))
        };

        if let Some(raw) = swift_raw {
            if let Ok(parsed) = serde_json::from_str::<SwiftBatchResp>(&raw) {
                if parsed.ok && parsed.translations.len() == unique_lines.len() {
                    for (orig_group, tr) in
                        unique_groups.iter().zip(parsed.translations.into_iter())
                    {
                        for &orig_idx in orig_group {
                            if translated_slots[orig_idx].is_none() {
                                translated_slots[orig_idx] = Some(tr.clone());
                            }
                        }
                    }
                    return Ok(build_partial_result(
                        &blocks,
                        &translated_slots,
                        &source_lang,
                        &target,
                        &engine,
                        &full_original,
                    ));
                }
                if parsed.code == "cancelled" {
                    return Err(TranslationFailure::RuntimeError("cancelled".to_string()));
                }
                if parsed.code == "not_installed" || parsed.code == "unsupported_pair" {
                    return Err(TranslationFailure::NeedsAppleLanguagePack {
                        source_lang,
                        target_lang: target,
                    });
                }
                if parsed.code != "unsupported_os" {
                    return Err(TranslationFailure::RuntimeError(parsed.error));
                }
            }
        }
    }

    let step = chunk_size.clamp(3, 5);
    let addon_engine = "addon_gguf".to_string();
    let unique_idx_list: Vec<usize> = (0..unique_lines.len()).collect();
    for chunk_uids in unique_idx_list.chunks(step) {
        if is_cancelled() {
            return Err(TranslationFailure::RuntimeError("cancelled".to_string()));
        }
        let chunk_lines: Vec<String> = chunk_uids
            .iter()
            .map(|&uid| unique_lines[uid].clone())
            .collect();
        let translated_chunk =
            translate_lines_via_addon(&source_lang, &target, &chunk_lines).map_err(|detail| {
                #[cfg(has_apple_translation_bridge)]
                let major = unsafe { bridge::omni_swift_macos_major_version() };
                #[cfg(not(has_apple_translation_bridge))]
                let major = 0i32;
                TranslationFailure::UnsupportedMacOs {
                    macos_major: major,
                    detail,
                }
            })?;

        for (&uid, tr) in chunk_uids.iter().zip(translated_chunk.into_iter()) {
            for &orig_idx in &unique_groups[uid] {
                if translated_slots[orig_idx].is_none() {
                    done_count += 1;
                }
                translated_slots[orig_idx] = Some(tr.clone());
            }
        }

        let partial = build_partial_result(
            &blocks,
            &translated_slots,
            &source_lang,
            &target,
            &addon_engine,
            &full_original,
        );
        on_progress(partial, done_count, total);
    }

    Ok(build_partial_result(
        &blocks,
        &translated_slots,
        &source_lang,
        &target,
        &addon_engine,
        &full_original,
    ))
}

/// Run offline Vision OCR + automatic language detection + progressive translation on cropped PNG bytes.
pub fn translate_region_png(
    png_bytes: &[u8],
    target_lang: &str,
) -> Result<LiveTranslationResult, TranslationFailure> {
    let blocks =
        recognize_text_blocks_from_png(png_bytes).map_err(TranslationFailure::OcrFailed)?;
    translate_blocks_chunked(blocks, target_lang, false, 4, || false, |_, _, _| {})
}

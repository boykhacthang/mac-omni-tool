use crate::i18n::{set_lang, set_theme, UiPrefs};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfigBackup {
    pub schema_version: u32,
    pub app_version: String,
    pub ui_prefs: UiPrefs,
    pub input_config: core_input::InputAutomationConfig,
    pub window_shortcuts: Vec<core_window::WindowShortcutBinding>,
    pub duplicate_excludes: Vec<String>,
    pub clipboard_settings: core_clipboard::ClipboardSettings,
}

/// Serialize all user-configurable settings into a pretty-printed JSON backup string.
pub fn export_config_json() -> Result<String, String> {
    let backup = AppConfigBackup {
        schema_version: 1,
        app_version: crate::updater::CURRENT_VERSION.to_string(),
        ui_prefs: crate::i18n::get_ui_prefs(),
        input_config: core_input::get_input_config(),
        window_shortcuts: core_window::get_window_shortcuts(),
        duplicate_excludes: core_cleaner::get_duplicate_exclude_list(),
        clipboard_settings: core_clipboard::get_clipboard_settings(),
    };
    serde_json::to_string_pretty(&backup)
        .map_err(|e| format!("Không thể xuất cấu hình JSON: {}", e))
}

/// Validate and apply a JSON configuration backup string across all modules.
pub fn import_config_json(raw: &str) -> Result<AppConfigBackup, String> {
    let backup: AppConfigBackup = serde_json::from_str(raw)
        .map_err(|e| format!("File cấu hình JSON không hợp lệ: {}", e))?;
    if backup.schema_version == 0 || backup.schema_version > 10 {
        return Err(format!(
            "Phiên bản schema cấu hình không được hỗ trợ: {}",
            backup.schema_version
        ));
    }

    set_lang(&backup.ui_prefs.lang);
    set_theme(&backup.ui_prefs.theme);

    let applied_input = core_input::update_input_config(backup.input_config.clone());
    core_clipboard::set_clipboard_enabled(applied_input.clipboard_enabled);

    let _ = core_window::replace_window_shortcuts(backup.window_shortcuts.clone());
    core_input::sync_window_tiling_carbon_hotkeys();
    core_input::sync_feature_carbon_hotkeys();

    let _ = core_cleaner::set_duplicate_excludes(backup.duplicate_excludes.clone());
    let _ = core_clipboard::update_clipboard_settings(backup.clipboard_settings.clone());

    Ok(backup)
}

/// Prompt the user via native macOS Save dialog and write the JSON configuration backup.
pub fn export_config_with_dialog() -> Result<Option<String>, String> {
    let json = export_config_json()?;
    let script = "POSIX path of (choose file name with prompt \"Xuất cấu hình Mac Omni Tool (.json):\" default name \"mac-omni-tool-config.json\")";
    let out = std::process::Command::new("osascript")
        .args(["-e", script])
        .output()
        .map_err(|e| format!("Không thể mở hộp thoại lưu: {}", e))?;
    if !out.status.success() {
        return Ok(None);
    }
    let mut chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if chosen.is_empty() {
        return Ok(None);
    }
    if !chosen.to_lowercase().ends_with(".json") {
        chosen.push_str(".json");
    }
    std::fs::write(&chosen, json)
        .map_err(|e| format!("Lỗi ghi file '{}': {}", chosen, e))?;
    Ok(Some(chosen))
}

/// Prompt the user via native macOS Open dialog and import a `.json` configuration backup.
pub fn import_config_with_dialog() -> Result<Option<String>, String> {
    let script = "POSIX path of (choose file with prompt \"Chọn file cấu hình Mac Omni Tool (.json):\" of type {\"json\", \"public.json\"})";
    let out = std::process::Command::new("osascript")
        .args(["-e", script])
        .output()
        .map_err(|e| format!("Không thể mở hộp thoại chọn file: {}", e))?;
    if !out.status.success() {
        return Ok(None);
    }
    let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if chosen.is_empty() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&chosen)
        .map_err(|e| format!("Không thể đọc file '{}': {}", chosen, e))?;
    let _ = import_config_json(&raw)?;
    Ok(Some(chosen))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_export_config_json_roundtrip_parse() {
        let json = export_config_json().expect("export_config_json must succeed");
        let parsed: AppConfigBackup =
            serde_json::from_str(&json).expect("exported JSON must deserialize");
        assert_eq!(parsed.schema_version, 1);
        assert!(!parsed.window_shortcuts.is_empty());

        // Reject invalid JSON or unsupported schema_version
        assert!(import_config_json("{invalid").is_err());
        let bad_schema = json.replacen("\"schema_version\": 1", "\"schema_version\": 999", 1);
        assert!(import_config_json(&bad_schema).is_err());
    }
}

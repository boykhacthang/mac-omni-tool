use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

include!(concat!(env!("OUT_DIR"), "/generated_locales.rs"));

#[derive(Debug, Clone, Deserialize)]
struct RawLocaleMeta {
    code: String,
    name: String,
    short: String,
    #[serde(default)]
    cjk: bool,
}

#[derive(Debug, Deserialize)]
struct RawLocaleFile {
    #[serde(rename = "_meta")]
    meta: RawLocaleMeta,
    strings: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct LocaleMeta {
    pub code: &'static str,
    pub name: &'static str,
    pub short: &'static str,
    pub needs_cjk: bool,
}

struct LoadedLocale {
    meta: LocaleMeta,
    strings: HashMap<&'static str, &'static str>,
}

struct LocaleRegistry {
    locales: Vec<LoadedLocale>,
    metas: &'static [LocaleMeta],
    default_vi_idx: usize,
    fallback_en_idx: usize,
}

const UNINIT_LANG_IDX: usize = usize::MAX;
static CURRENT_LANG_IDX: AtomicUsize = AtomicUsize::new(UNINIT_LANG_IDX);
static IS_LIGHT: AtomicBool = AtomicBool::new(false);
static PREFS_LOCK: OnceLock<Mutex<UiPrefs>> = OnceLock::new();
static LOCALE_REGISTRY: OnceLock<LocaleRegistry> = OnceLock::new();

pub const POPUP_STRING_KEYS: &[&str] = &[
    "popup.copy",
    "popup.cut",
    "popup.paste_plain",
    "popup.open_url",
    "popup.send_email",
    "popup.web_search",
    "popup.open_maps",
    "popup.text_tools",
    "popup.click_to_copy",
    "popup.quick_translate",
    "popup.translating",
    "popup.not_installed",
    "popup.translation_failed",
    "popup.copy_translation",
    "popup.close",
    "popup.case_upper",
    "popup.case_lower",
    "popup.case_title",
    "popup.lang_vi",
    "popup.lang_en",
    "popup.lang_ja",
    "popup.lang_zh_hans",
    "popup.lang_zh_hant",
];

fn text_has_cjk(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c as u32,
            0x3000..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF
        )
    })
}

fn leak_str(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn registry() -> &'static LocaleRegistry {
    LOCALE_REGISTRY.get_or_init(|| {
        let mut locales = Vec::with_capacity(EMBEDDED_LOCALE_JSONS.len());
        let mut metas_vec = Vec::with_capacity(EMBEDDED_LOCALE_JSONS.len());

        for (file_code, raw_json) in EMBEDDED_LOCALE_JSONS {
            let parsed: RawLocaleFile = serde_json::from_str(raw_json)
                .unwrap_or_else(|e| panic!("Invalid locale JSON '{file_code}.json': {e}"));
            let needs_cjk = parsed.meta.cjk || text_has_cjk(&parsed.meta.name);
            let meta = LocaleMeta {
                code: leak_str(parsed.meta.code),
                name: leak_str(parsed.meta.name),
                short: leak_str(parsed.meta.short),
                needs_cjk,
            };
            let mut map = HashMap::with_capacity(parsed.strings.len());
            for (k, v) in parsed.strings {
                map.insert(leak_str(k), leak_str(v));
            }
            metas_vec.push(meta.clone());
            locales.push(LoadedLocale { meta, strings: map });
        }

        assert!(
            !locales.is_empty(),
            "At least one locale file must exist in locales/*.json"
        );

        let default_vi_idx = locales
            .iter()
            .position(|l| l.meta.code.eq_ignore_ascii_case("vi"))
            .unwrap_or(0);
        let fallback_en_idx = locales
            .iter()
            .position(|l| l.meta.code.eq_ignore_ascii_case("en"))
            .unwrap_or(0);
        let metas: &'static [LocaleMeta] = Box::leak(metas_vec.into_boxed_slice());

        LocaleRegistry {
            locales,
            metas,
            default_vi_idx,
            fallback_en_idx,
        }
    })
}

fn find_locale_idx(code: &str) -> usize {
    let reg = registry();
    let trimmed = code.trim();
    if let Some(pos) = reg
        .locales
        .iter()
        .position(|l| l.meta.code.eq_ignore_ascii_case(trimmed))
    {
        return pos;
    }
    reg.default_vi_idx
}

#[inline]
fn current_lang_idx() -> usize {
    let reg = registry();
    let raw = CURRENT_LANG_IDX.load(Ordering::Relaxed);
    if raw < reg.locales.len() {
        raw
    } else {
        reg.default_vi_idx
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiPrefs {
    pub lang: String,
    pub theme: String,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            lang: "vi".to_string(),
            theme: "dark".to_string(),
        }
    }
}

fn prefs_path() -> PathBuf {
    core_clipboard::app_data_dir().join("ui_prefs.json")
}

pub fn init_ui_prefs() -> UiPrefs {
    let mut loaded = std::fs::read_to_string(prefs_path())
        .ok()
        .and_then(|s| serde_json::from_str::<UiPrefs>(&s).ok())
        .unwrap_or_default();
    let idx = find_locale_idx(&loaded.lang);
    let canonical_code = registry().locales[idx].meta.code;
    loaded.lang = canonical_code.to_string();
    CURRENT_LANG_IDX.store(idx, Ordering::Relaxed);
    IS_LIGHT.store(loaded.theme == "light", Ordering::Relaxed);
    let lock = PREFS_LOCK.get_or_init(|| Mutex::new(loaded.clone()));
    if let Ok(mut guard) = lock.lock() {
        *guard = loaded.clone();
    }
    loaded
}

fn save_ui_prefs(prefs: &UiPrefs) {
    if cfg!(test) {
        return;
    }
    if let Ok(json) = serde_json::to_string_pretty(prefs) {
        let _ = std::fs::write(prefs_path(), json);
    }
}

pub fn get_ui_prefs() -> UiPrefs {
    let lock = PREFS_LOCK.get_or_init(|| Mutex::new(UiPrefs::default()));
    lock.lock().unwrap().clone()
}

pub fn available_locales() -> &'static [LocaleMeta] {
    registry().metas
}

pub fn current_locale_meta() -> &'static LocaleMeta {
    let reg = registry();
    &reg.metas[current_lang_idx()]
}

pub fn is_vi() -> bool {
    current_lang().eq_ignore_ascii_case("vi")
}

pub fn current_lang() -> &'static str {
    current_locale_meta().code
}

pub fn current_locale_needs_cjk_font() -> bool {
    current_locale_meta().needs_cjk
}

pub fn next_lang_code() -> &'static str {
    let reg = registry();
    let next_idx = (current_lang_idx() + 1) % reg.locales.len();
    reg.locales[next_idx].meta.code
}

pub fn set_lang(lang: &str) {
    let reg = registry();
    let trimmed = lang.trim();
    let idx = reg
        .locales
        .iter()
        .position(|l| l.meta.code.eq_ignore_ascii_case(trimmed))
        .unwrap_or(reg.fallback_en_idx);
    let canonical = reg.locales[idx].meta.code;
    CURRENT_LANG_IDX.store(idx, Ordering::Relaxed);
    let lock = PREFS_LOCK.get_or_init(|| Mutex::new(UiPrefs::default()));
    if let Ok(mut guard) = lock.lock() {
        guard.lang = canonical.to_string();
        save_ui_prefs(&guard);
    }
}

pub fn is_light_theme() -> bool {
    IS_LIGHT.load(Ordering::Relaxed)
}

#[allow(dead_code)]
pub fn current_theme() -> &'static str {
    if is_light_theme() {
        "light"
    } else {
        "dark"
    }
}

pub fn set_theme(theme: &str) {
    let light = theme.eq_ignore_ascii_case("light");
    IS_LIGHT.store(light, Ordering::Relaxed);
    let lock = PREFS_LOCK.get_or_init(|| Mutex::new(UiPrefs::default()));
    if let Ok(mut guard) = lock.lock() {
        guard.theme = if light {
            "light".to_string()
        } else {
            "dark".to_string()
        };
        save_ui_prefs(&guard);
    }
}

/// Fast zero-allocation lookup in active locale JSON, falling back to `en.json` then `key`.
#[inline]
pub fn t(key: &'static str) -> &'static str {
    let reg = registry();
    let idx = current_lang_idx();
    if let Some(&val) = reg.locales[idx].strings.get(key) {
        return val;
    }
    if idx != reg.fallback_en_idx {
        if let Some(&val) = reg.locales[reg.fallback_en_idx].strings.get(key) {
            return val;
        }
    }
    key
}

/// Parameterized lookup substituting `{name}` placeholders cleanly across any word order.
pub fn tf(key: &'static str, args: &[(&str, &str)]) -> String {
    let mut out = t(key).to_string();
    for &(name, val) in args {
        let needle = format!("{{{name}}}");
        out = out.replace(&needle, val);
    }
    out
}

/// Serialize all selection-popup UI strings for the active language as a flat JSON object.
pub fn selection_popup_strings_json() -> String {
    let mut map = HashMap::with_capacity(POPUP_STRING_KEYS.len());
    for &k in POPUP_STRING_KEYS {
        map.insert(k, t(k));
    }
    serde_json::to_string(&map).unwrap_or_else(|_| "{}".to_string())
}

pub fn translate_window_action(action: &str, fallback_label: &str) -> String {
    match action {
        "left_half" => t("i18n.left_half_1_2_left").to_string(),
        "right_half" => t("i18n.right_half_1_2_right").to_string(),
        "top_half" => t("i18n.top_half_1_2_top").to_string(),
        "bottom_half" => t("i18n.bottom_half_1_2_bottom").to_string(),
        "maximize" => t("i18n.full_screen_maximize").to_string(),
        "center" => t("i18n.center_75_pct").to_string(),
        "top_left" => t("i18n.top_left_quarter_1_4").to_string(),
        "top_right" => t("i18n.top_right_quarter_1_4").to_string(),
        "bottom_left" => t("i18n.bottom_left_quarter_1_4").to_string(),
        "bottom_right" => t("i18n.bottom_right_quarter_1_4").to_string(),
        "first_third" => t("i18n.left_one_third_1_3").to_string(),
        "center_third" => t("i18n.center_one_third_1_3").to_string(),
        "last_third" | "one_third_right" => {
            t("i18n.right_one_third_1_3").to_string()
        }
        "first_two_thirds" | "two_thirds_left" => {
            t("i18n.left_two_thirds_2_3").to_string()
        }
        "last_two_thirds" => t("i18n.right_two_thirds_2_3").to_string(),
        "next_display" => t("i18n.move_next_display")
        .to_string(),
        "restore" => t("i18n.restore_previous_size_undo")
        .to_string(),
        _ => fallback_label.to_string(),
    }
}

pub fn translate_window_category(cat: &str) -> &'static str {
    match cat {
        "Chia 1/2" => t("i18n.halves_1_2"),
        "Bố Cục Lớn" => t("i18n.large_layouts"),
        "Chia 1/4 Góc" => t("i18n.quarters_1_4"),
        "Tỷ Lệ 2/3 & Màn Hình" => t("i18n.k_2_3_ratio_displays"),
        _ => t("i18n.all_layouts"),
    }
}

/// Complete 20 mouse button action options matching `ui/js/locales/en.js` & `vi.js`.
pub const MOUSE_ACTION_OPTIONS: &[&str] = &[
    "default",
    "space_right",
    "space_left",
    "browser_forward",
    "browser_back",
    "mission_control",
    "app_expose",
    "show_desktop",
    "launchpad",
    "tab_next",
    "tab_prev",
    "close_tab",
    "new_tab",
    "screenshot",
    "screenshot_full_edit",
    "screenshot_full_copy",
    "clipboard_popup",
    "open_dashboard",
    "disabled",
];

pub fn translate_mouse_action(action: &str) -> &'static str {
    match action {
        "default" => t("i18n.default_app_behavior_pass_through"),
        "space_right" => t("i18n.next_desktop_space_if_1"),
        "space_left" => t("i18n.previous_desktop_space_if_1"),
        "browser_forward" => t("i18n.browser_finder_forward_cmd_plus"),
        "browser_back" => t("i18n.browser_finder_back_cmd_plus"),
        "mission_control" => t("i18n.mission_control_f3"),
        "app_expose" => t("i18n.app_expos"),
        "show_desktop" => t("i18n.show_desktop_f11"),
        "launchpad" => t("i18n.launchpad"),
        "tab_next" => t("i18n.next_tab_ctrl_plus_tab"),
        "tab_prev" => t("i18n.previous_tab_ctrl_plus_shift"),
        "close_tab" => t("i18n.close_tab_cmd_plus_w"),
        "new_tab" => t("i18n.new_tab_cmd_plus_t"),
        "screenshot" => t("i18n.screenshot_region_capture"),
        "screenshot_full_edit" => t("i18n.fullscreen_screenshot_plus_annotate"),
        "screenshot_full_copy" => t("i18n.fullscreen_screenshot_plus_instant_copy"),
        "clipboard_popup" => t("i18n.clipboard_drawer"),
        "alt_tab" => t("i18n.alt_tab_window_switcher"),
        "open_dashboard" => t("i18n.open_mac_omni_tool_dashboard"),
        "copy" => t("i18n.copy_cmd_plus_c"),
        "paste" => t("i18n.paste_cmd_plus_v"),
        "disabled" | "none" => t("i18n.disabled_ignore_button"),
        _ => t("i18n.default_app_behavior"),
    }
}

pub const CHORD_ACTION_OPTIONS: &[&str] = &[
    "mission_control",
    "app_expose",
    "show_desktop",
    "launchpad",
    "clipboard_popup",
    "screenshot",
];

pub fn translate_chord_action(action: &str) -> &'static str {
    match action {
        "mission_control" => t("i18n.mission_control"),
        "app_expose" => t("i18n.app_expos"),
        "show_desktop" => t("i18n.show_desktop"),
        "launchpad" => t("i18n.launchpad"),
        "clipboard_popup" => t("i18n.clipboard_drawer"),
        "alt_tab" => t("i18n.alt_tab_switcher"),
        "screenshot" => t("i18n.region_screenshot"),
        _ => t("i18n.mission_control"),
    }
}

pub const SINGLE_SPACE_FALLBACK_OPTIONS: &[&str] = &[
    "passthrough",
    "ignore",
    "mission_control",
];

pub fn translate_single_space_fallback(mode: &str) -> &'static str {
    match mode {
        "passthrough" => t("i18n.pass_through_app_browser_back"),
        "ignore" => t("i18n.ignore_do_nothing_when_only"),
        "mission_control" => t("i18n.open_mission_control_instead"),
        _ => t("i18n.pass_through_app_browser_back"),
    }
}

pub const MENUBAR_MODE_OPTIONS: &[&str] = &[
    "temp_cpu",
    "temp_cpu_ram",
    "cpu_ram",
    "cpu_only",
    "temp_only",
    "ram_only",
    "ram_gb",
    "net_speed",
    "temp_net",
    "icon_only",
    "icon_name",
    "custom",
    "hidden",
];

pub fn translate_menubar_mode(mode: &str) -> &'static str {
    match mode {
        "temp_cpu" => t("i18n.temp_plus_cpu_pct_default"),
        "temp_cpu_ram" => t("i18n.temp_plus_cpu_pct_plus"),
        "cpu_ram" => t("i18n.cpu_pct_plus_ram_pct"),
        "cpu_only" => t("i18n.cpu_pct_only"),
        "temp_only" => t("i18n.cpu_temp_only_c"),
        "ram_only" => t("i18n.ram_pct_only"),
        "ram_gb" => t("i18n.ram_used_total_gb"),
        "net_speed" => t("i18n.network_speed"),
        "temp_net" => t("i18n.temp_plus_net_speed"),
        "icon_only" => t("i18n.icon_only_minimal"),
        "icon_name" => t("i18n.icon_plus_omni"),
        "custom" => t("i18n.custom_metrics"),
        "hidden" => t("i18n.hide_menu_bar_icon"),
        _ => t("i18n.temp_plus_cpu_pct_default"),
    }
}

pub fn translate_audio_kind(kind: &str) -> String {
    match kind {
        "Loa ngoài MacBook" => t("i18n.macbook_speakers").to_string(),
        "Micro MacBook" => t("i18n.macbook_microphone").to_string(),
        "Tai nghe Bluetooth" => t("i18n.bluetooth_headphones").to_string(),
        "Loa Màn hình" => t("i18n.display_audio").to_string(),
        "Tai nghe có dây" => t("i18n.wired_headphones").to_string(),
        "Thiết bị Âm thanh" | "Thiết bị âm thanh" => {
            t("i18n.audio_device").to_string()
        }
        other => other.to_string(),
    }
}

pub fn translate_cleaner_category(cat: &str) -> String {
    match cat {
        "User App Cache" => t("i18n.user_app_cache").to_string(),
        "App & System Logs" => t("i18n.app_system_logs")
        .to_string(),
        "Xcode DerivedData" => "Xcode DerivedData".to_string(),
        "Cargo Cache" => t("i18n.cargo_cache_rust").to_string(),
        "npm Cache" => t("i18n.npm_cache_node_js").to_string(),
        "Trash (Thùng rác)" => t("i18n.trash_trash").to_string(),
        "File SQL (.sql)" => t("i18n.sql_file_sql").to_string(),
        "Hình ảnh" | "Image" => t("i18n.image").to_string(),
        "Video" => "Video".to_string(),
        "Âm thanh" | "Audio" => t("i18n.audio").to_string(),
        "Tài liệu" | "Document" => t("i18n.document").to_string(),
        "Nén / Bộ cài" => t("i18n.archive_installer").to_string(),
        "Khác" | "Other" => t("i18n.other").to_string(),
        "Phần mềm / Bộ cài" => t("i18n.installer_disk_image").to_string(),
        "Tệp nén" => t("i18n.archive").to_string(),
        "Dữ liệu" => t("i18n.data_file").to_string(),
        "Disk Image (.dmg/.iso)" => {
            t("i18n.disk_image_dmg_iso").to_string()
        }
        "Archive (.zip/.tar)" => t("i18n.archive_zip_tar").to_string(),
        "Data / Model / VM" => {
            t("i18n.data_model_vm").to_string()
        }
        "Application Support" => {
            t("i18n.application_support").to_string()
        }
        "Preferences" => t("i18n.preferences_plist").to_string(),
        "Caches" => t("i18n.caches").to_string(),
        "Saved State" => t("i18n.saved_state").to_string(),
        "Logs" => t("i18n.logs").to_string(),
        "Containers" => t("i18n.sandbox_container").to_string(),
        "LaunchAgents" => t("i18n.launchagent").to_string(),
        "Running Process" => t("i18n.running_process").to_string(),
        "LaunchAgent" => t("i18n.orphaned_launchagent").to_string(),
        other => other.to_string(),
    }
}

pub fn translate_scan_message(msg: &str) -> String {
    if msg.is_empty() {
        return t("cleaner.scan_ready").to_string();
    }
    if is_vi() {
        return msg.to_string();
    }
    if let Some(folder) = msg.strip_prefix("Đang quét thư mục ~/") {
        let f = folder.trim_end_matches('.').trim();
        return tf("cleaner.scan_folder", &[("folder", f)]);
    }
    if let Some(folder) = msg.strip_prefix("Đã quét xong ~/") {
        return tf("cleaner.scan_folder_done", &[("folder", folder)]);
    }
    if let Some(item) = msg.strip_prefix("Đang quét: ") {
        return tf("cleaner.scan_item", &[("item", item)]);
    }
    if msg.contains("Bước 1/3:") {
        return t("cleaner.scan_step1").to_string();
    }
    if msg.contains("Bước 2/3:") {
        return t("cleaner.scan_step2").to_string();
    }
    if msg.contains("Bước 3/3:") {
        return t("cleaner.scan_step3").to_string();
    }
    if msg.contains("Đang đối chiếu nội dung tệp") {
        return t("cleaner.scan_comparing").to_string();
    }
    if msg.contains("Đang quét hệ thống") {
        return t("cleaner.scan_filesystem").to_string();
    }
    if msg.contains("Hoàn tất") || msg.starts_with("Đã quét xong") {
        return t("cleaner.scan_completed").to_string();
    }
    msg.to_string()
}

pub fn translate_power_source(src: &str) -> String {
    match src {
        "AC Power" | "Sạc điện (AC)" => t("i18n.ac_power").to_string(),
        "Battery Power" | "Pin" => t("i18n.battery_power").to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::Path;

    fn extract_placeholders(s: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{' {
                if let Some(rel_end) = s[i + 1..].find('}') {
                    let inner = &s[i + 1..i + 1 + rel_end];
                    if !inner.is_empty()
                        && inner
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_')
                    {
                        out.insert(inner.to_string());
                    }
                    i = i + 1 + rel_end + 1;
                    continue;
                }
            }
            i += 1;
        }
        out
    }

    fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    collect_rs_files(&p, out);
                } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                    out.push(p);
                }
            }
        }
    }

    fn extract_t_and_tf_keys_from_src(src: &str, out: &mut BTreeSet<String>) {
        let bytes = src.as_bytes();
        let n = bytes.len();
        let mut i = 0;
        while i < n {
            // Skip line comments
            if bytes[i..].starts_with(b"//") {
                if let Some(nl) = bytes[i..].iter().position(|&b| b == b'\n') {
                    i += nl + 1;
                } else {
                    break;
                }
                continue;
            }
            // Skip block comments
            if bytes[i..].starts_with(b"/*") {
                i += 2;
                let mut depth = 1usize;
                while i < n && depth > 0 {
                    if bytes[i..].starts_with(b"/*") {
                        depth += 1;
                        i += 2;
                    } else if bytes[i..].starts_with(b"*/") {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                continue;
            }
            // Skip normal string literals
            if bytes[i] == b'"' {
                i += 1;
                while i < n {
                    if bytes[i] == b'\\' {
                        i += 2;
                    } else if bytes[i] == b'"' {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
                continue;
            }

            let matched_fn = if bytes[i..].starts_with(b"tf")
                && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'))
                && i + 2 < n
                && (bytes[i + 2].is_ascii_whitespace() || bytes[i + 2] == b'(')
            {
                Some(2)
            } else if bytes[i..].starts_with(b"t")
                && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'))
                && i + 1 < n
                && (bytes[i + 1].is_ascii_whitespace() || bytes[i + 1] == b'(')
            {
                Some(1)
            } else {
                None
            };

            if let Some(fn_len) = matched_fn {
                // Skip method calls like `.t(`
                let mut b = i;
                while b > 0 && bytes[b - 1].is_ascii_whitespace() {
                    b -= 1;
                }
                if b > 0 && bytes[b - 1] == b'.' {
                    i += fn_len;
                    continue;
                }
                let mut p = i + fn_len;
                while p < n && bytes[p].is_ascii_whitespace() {
                    p += 1;
                }
                if p < n && bytes[p] == b'(' {
                    p += 1;
                    while p < n && bytes[p].is_ascii_whitespace() {
                        p += 1;
                    }
                    if p < n && bytes[p] == b'"' {
                        let start = p + 1;
                        let mut end = start;
                        while end < n && bytes[end] != b'"' {
                            if bytes[end] == b'\\' {
                                end += 2;
                            } else {
                                end += 1;
                            }
                        }
                        if end < n {
                            out.insert(src[start..end].to_string());
                            i = end + 1;
                            continue;
                        }
                    }
                }
            }
            i += 1;
        }
    }

    #[test]
    fn test_all_locales_valid_and_match_en_keys() {
        let reg = registry();
        assert!(reg.locales.len() >= 2, "Expected at least vi and en locales");

        let mut seen_codes = BTreeSet::new();
        let en_locale = &reg.locales[reg.fallback_en_idx];
        assert_eq!(en_locale.meta.code, "en");
        let en_keys: BTreeSet<&str> = en_locale.strings.keys().copied().collect();

        for loc in &reg.locales {
            assert!(!loc.meta.code.trim().is_empty());
            assert!(!loc.meta.name.trim().is_empty());
            assert!(!loc.meta.short.trim().is_empty());
            assert!(
                seen_codes.insert(loc.meta.code),
                "Duplicate locale code: {}",
                loc.meta.code
            );

            let loc_keys: BTreeSet<&str> = loc.strings.keys().copied().collect();
            let missing: Vec<&&str> = en_keys.difference(&loc_keys).collect();
            let extra: Vec<&&str> = loc_keys.difference(&en_keys).collect();
            assert!(
                missing.is_empty(),
                "Locale '{}' missing keys present in en.json: {:?}",
                loc.meta.code,
                missing
            );
            assert!(
                extra.is_empty(),
                "Locale '{}' has extra keys not in en.json: {:?}",
                loc.meta.code,
                extra
            );

            for &k in &en_keys {
                let en_v = en_locale.strings[k];
                let v = loc.strings[k];
                assert!(
                    !v.trim().is_empty(),
                    "Locale '{}' has empty value for key '{}'",
                    loc.meta.code,
                    k
                );
                assert_eq!(
                    extract_placeholders(en_v),
                    extract_placeholders(v),
                    "Placeholder mismatch in locale '{}' for key '{}'",
                    loc.meta.code,
                    k
                );
            }
        }
    }

    #[test]
    fn test_all_source_keys_exist_in_en_json() {
        let reg = registry();
        let en_keys: BTreeSet<String> = reg.locales[reg.fallback_en_idx]
            .strings
            .keys()
            .map(|k| (*k).to_string())
            .collect();

        let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut rs_files = Vec::new();
        collect_rs_files(&src_dir, &mut rs_files);

        let mut used_keys = BTreeSet::new();
        for &k in POPUP_STRING_KEYS {
            used_keys.insert(k.to_string());
        }
        for path in rs_files {
            let content = std::fs::read_to_string(&path).unwrap();
            extract_t_and_tf_keys_from_src(&content, &mut used_keys);
        }

        let missing: Vec<&String> = used_keys.difference(&en_keys).collect();
        let unused: Vec<&String> = en_keys.difference(&used_keys).collect();
        assert!(
            missing.is_empty(),
            "Keys used in Rust source missing from locales/en.json: {:?}",
            missing
        );
        assert!(
            unused.is_empty(),
            "Unused keys in locales/en.json: {:?}",
            unused
        );
    }

    #[test]
    fn test_tf_interpolation_and_fallback() {
        let prev = current_lang();
        set_lang("en");
        let rendered = tf("update.skip_version", &[("version", "2.5.0")]);
        assert_eq!(rendered, "📌 Skip v2.5.0");

        let missing_key = "nonexistent.sample.key";
        assert_eq!(t(missing_key), missing_key);

        let nxt = next_lang_code();
        assert_ne!(nxt, "en");

        set_lang("vi");
        let popup_json = selection_popup_strings_json();
        let parsed: serde_json::Value = serde_json::from_str(&popup_json).unwrap();
        assert_eq!(parsed["popup.cut"], "Cắt");

        set_lang(prev);
    }
}

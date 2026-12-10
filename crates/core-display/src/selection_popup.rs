//! Native macOS Cocoa quick selection action popup above highlighted text.

#[cfg(has_apple_translation_bridge)]
use std::ffi::{c_char, CString};

#[cfg(has_apple_translation_bridge)]
mod bridge {
    use super::c_char;
    extern "C" {
        pub fn omni_swift_try_show_selection_popup(
            cg_x: f64,
            cg_y: f64,
            target_lang_ptr: *const c_char,
            prefer_chrome: i32,
            excluded_json_ptr: *const c_char,
            strings_json_ptr: *const c_char,
        ) -> i32;
        pub fn omni_swift_hide_selection_popup();
        pub fn omni_swift_is_selection_popup_visible() -> i32;
        pub fn omni_swift_is_point_in_selection_popup(cg_x: f64, cg_y: f64) -> i32;
        pub fn omni_swift_hide_selection_popup_if_outside(cg_x: f64, cg_y: f64) -> i32;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionKind {
    Url,
    Email,
    PlainText,
}

/// Classify a highlighted selection into URL, email address, or general plain text.
pub fn classify_selection_kind(text: &str) -> SelectionKind {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace()) {
        return SelectionKind::PlainText;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") || low.starts_with("www.") {
        return SelectionKind::Url;
    }
    if let Some(at_pos) = trimmed.find('@') {
        let domain = &trimmed[at_pos + 1..];
        if at_pos > 0 && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') {
            return SelectionKind::Email;
        }
    }
    if let Some(dot_pos) = trimmed.rfind('.') {
        let tld = trimmed[dot_pos + 1..].to_ascii_lowercase();
        if matches!(
            tld.as_str(),
            "com" | "org" | "net" | "io" | "dev" | "ai" | "app" | "vn" | "jp" | "co" | "edu"
                | "gov" | "info" | "me" | "xyz"
        ) && trimmed.len() >= 4
        {
            return SelectionKind::Url;
        }
    }
    SelectionKind::PlainText
}

fn format_vnd_badge(amount: f64) -> String {
    if amount >= 1_000_000.0 {
        format!("≈ {:.2}M ₫", amount / 1_000_000.0)
    } else if amount >= 1_000.0 {
        format!("≈ {}k ₫", (amount / 1000.0).round() as i64)
    } else {
        format!("≈ {} ₫", amount.round() as i64)
    }
}

/// Offline instant converter for highlighted currency, temperature, metric/imperial units, and timezones.
pub fn quick_convert_selection(raw: &str) -> Option<String> {
    let text = raw.trim();
    if text.is_empty() || text.len() > 48 || text.contains('\n') {
        return None;
    }

    // 1. Timezone HH:MM TZ -> Vietnam (UTC+7)
    let parts: Vec<&str> = text.split_whitespace().collect();
    if parts.len() == 2 {
        if let Some((h_str, m_str)) = parts[0].split_once(':') {
            if let (Ok(hh), Ok(mm)) = (h_str.parse::<i32>(), m_str.parse::<i32>()) {
                if (0..=23).contains(&hh) && (0..=59).contains(&mm) && m_str.len() == 2 {
                    let off = match parts[1].to_ascii_uppercase().as_str() {
                        "JST" | "KST" => Some(9),
                        "SGT" | "CST" => Some(8),
                        "UTC" | "GMT" => Some(0),
                        "PST" => Some(-8),
                        "PDT" => Some(-7),
                        "EST" => Some(-5),
                        "EDT" => Some(-4),
                        _ => None,
                    };
                    if let Some(src_off) = off {
                        let vn_min = ((hh * 60 + mm) + (7 - src_off) * 60).rem_euclid(1440);
                        return Some(format!("{:02}:{:02} VN", vn_min / 60, vn_min % 60));
                    }
                }
            }
        }
    }

    // 2. Currency prefix/suffix -> VND
    let rates: &[(&str, f64)] = &[
        ("US$", 25_400.0),
        ("USD", 25_400.0),
        ("$", 25_400.0),
        ("JPY", 168.0),
        ("¥", 168.0),
        ("￥", 168.0),
        ("EUR", 27_400.0),
        ("€", 27_400.0),
        ("GBP", 32_200.0),
        ("£", 32_200.0),
        ("CNY", 3_520.0),
        ("RMB", 3_520.0),
        ("KRW", 18.2),
        ("₩", 18.2),
        ("SGD", 19_000.0),
        ("AUD", 16_600.0),
        ("TWD", 790.0),
    ];
    let upper = text.to_uppercase();
    for &(sym, rate) in rates {
        if let Some(rest) = upper.strip_prefix(sym) {
            let num_s = rest.trim().replace(',', "");
            if let Ok(v) = num_s.parse::<f64>() {
                if v > 0.0 {
                    return Some(format_vnd_badge(v * rate));
                }
            }
        }
        if let Some(rest) = upper.strip_suffix(sym) {
            let num_s = rest.trim().replace(',', "");
            if let Ok(v) = num_s.parse::<f64>() {
                if v > 0.0 {
                    return Some(format_vnd_badge(v * rate));
                }
            }
        }
    }

    // 3. Temperature & Units
    let cleaned = text.replace('°', "").replace(' ', "");
    let low = cleaned.to_ascii_lowercase();
    for (unit, conv) in [
        ("f", (|v: f64| format!("{:.1}°C", (v - 32.0) * 5.0 / 9.0)) as fn(f64) -> String),
        ("c", |v| format!("{:.1}°F", v * 9.0 / 5.0 + 32.0)),
        ("km", |v| format!("{:.2} mi", v * 0.621371)),
        ("miles", |v| format!("{:.2} km", v * 1.60934)),
        ("mi", |v| format!("{:.2} km", v * 1.60934)),
        ("kg", |v| format!("{:.2} lb", v * 2.20462)),
        ("lbs", |v| format!("{:.2} kg", v * 0.453592)),
        ("lb", |v| format!("{:.2} kg", v * 0.453592)),
        ("cm", |v| format!("{:.2} in", v / 2.54)),
        ("inches", |v| format!("{:.1} cm", v * 2.54)),
        ("inch", |v| format!("{:.1} cm", v * 2.54)),
        ("in", |v| format!("{:.1} cm", v * 2.54)),
    ] {
        if let Some(num_part) = low.strip_suffix(unit) {
            if let Ok(v) = num_part.parse::<f64>() {
                return Some(conv(v));
            }
        }
    }

    None
}

/// Attempt to read currently highlighted text in the frontmost app via Accessibility and display
/// the floating Cocoa action bar right above the selection. Returns `true` if shown.
pub fn try_show_selection_popup_at(
    cg_x: f64,
    cg_y: f64,
    target_lang: &str,
    prefer_chrome: bool,
    excluded_bundles: &[String],
    ui_strings_json: &str,
) -> bool {
    #[cfg(has_apple_translation_bridge)]
    unsafe {
        let lang = if target_lang.trim().is_empty() {
            "vi"
        } else {
            target_lang.trim()
        };
        let Ok(c_lang) = CString::new(lang) else {
            return false;
        };
        let ex_json = serde_json::to_string(excluded_bundles).unwrap_or_else(|_| "[]".to_string());
        let Ok(c_ex) = CString::new(ex_json) else {
            return false;
        };
        let s_json = if ui_strings_json.trim().is_empty() {
            "{}"
        } else {
            ui_strings_json
        };
        let Ok(c_str) = CString::new(s_json) else {
            return false;
        };
        bridge::omni_swift_try_show_selection_popup(
            cg_x,
            cg_y,
            c_lang.as_ptr(),
            if prefer_chrome { 1 } else { 0 },
            c_ex.as_ptr(),
            c_str.as_ptr(),
        ) != 0
    }
    #[cfg(not(has_apple_translation_bridge))]
    {
        let _ = (
            cg_x,
            cg_y,
            target_lang,
            prefer_chrome,
            excluded_bundles,
            ui_strings_json,
        );
        false
    }
}

/// Immediately hide the floating selection action bar if currently visible.
pub fn hide_selection_popup() {
    #[cfg(has_apple_translation_bridge)]
    unsafe {
        bridge::omni_swift_hide_selection_popup();
    }
}

/// Return `true` while the floating selection action bar is visible.
pub fn is_selection_popup_visible() -> bool {
    #[cfg(has_apple_translation_bridge)]
    unsafe {
        bridge::omni_swift_is_selection_popup_visible() != 0
    }
    #[cfg(not(has_apple_translation_bridge))]
    {
        false
    }
}

/// Return `true` when CG point `(cg_x, cg_y)` lies inside the visible selection popup frame.
pub fn is_point_in_selection_popup(cg_x: f64, cg_y: f64) -> bool {
    #[cfg(has_apple_translation_bridge)]
    unsafe {
        bridge::omni_swift_is_point_in_selection_popup(cg_x, cg_y) != 0
    }
    #[cfg(not(has_apple_translation_bridge))]
    {
        let _ = (cg_x, cg_y);
        false
    }
}

/// Hide the popup if visible and `(cg_x, cg_y)` lies outside its bounds. Returns `true` if hidden.
pub fn hide_selection_popup_if_outside(cg_x: f64, cg_y: f64) -> bool {
    #[cfg(has_apple_translation_bridge)]
    unsafe {
        bridge::omni_swift_hide_selection_popup_if_outside(cg_x, cg_y) != 0
    }
    #[cfg(not(has_apple_translation_bridge))]
    {
        let _ = (cg_x, cg_y);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_selection_popup_url_and_email_detection() {
        assert_eq!(
            classify_selection_kind("https://github.com/boykhacthang"),
            SelectionKind::Url
        );
        assert_eq!(classify_selection_kind("www.google.com"), SelectionKind::Url);
        assert_eq!(classify_selection_kind("openai.com"), SelectionKind::Url);
        assert_eq!(
            classify_selection_kind("dev@example.com"),
            SelectionKind::Email
        );
        assert_eq!(
            classify_selection_kind("Hello world"),
            SelectionKind::PlainText
        );
        assert_eq!(
            classify_selection_kind("再診断の回答きました。"),
            SelectionKind::PlainText
        );
    }

    #[test]
    fn test_selection_quick_conversions() {
        assert_eq!(quick_convert_selection("$25").as_deref(), Some("≈ 635k ₫"));
        assert_eq!(
            quick_convert_selection("1500 JPY").as_deref(),
            Some("≈ 252k ₫")
        );
        assert_eq!(
            quick_convert_selection("72°F").as_deref(),
            Some("22.2°C")
        );
        assert_eq!(
            quick_convert_selection("25°C").as_deref(),
            Some("77.0°F")
        );
        assert_eq!(
            quick_convert_selection("10 km").as_deref(),
            Some("6.21 mi")
        );
        assert_eq!(
            quick_convert_selection("14:00 JST").as_deref(),
            Some("12:00 VN")
        );
        assert!(quick_convert_selection("Hello world").is_none());
    }
}

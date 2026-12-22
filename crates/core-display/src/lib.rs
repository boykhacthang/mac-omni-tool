//! `core-display`: Multi-monitor hardware/software brightness, Night Shift warmth filters,
//! macOS Dark/Light appearance switching, parallel multi-monitor screenshots, and CoreAudio management.

pub mod appearance;
pub mod audio;
pub mod brightness;
pub mod caffeine;
pub mod color_picker;
pub mod ddc;
pub mod ffi;
pub mod models;
pub mod ocr;
pub mod screenshot;
pub mod selection_popup;
pub mod translate;

pub use appearance::{is_dark_mode, set_dark_mode};
pub use audio::{
    classify_audio_device, get_audio_system_state, set_audio_device, set_audio_volume,
};
pub use brightness::{
    compute_gamma_channels, get_display_system_state, list_displays, reset_all_display_filters,
    set_display_brightness, set_display_color_filter,
};
pub use caffeine::{get_keep_awake_status, set_keep_awake, stop_keep_awake, KeepAwakeStatus};
pub use color_picker::{format_sampled_color, sample_rgba_pixel, SampledColor};
pub use ddc::{
    build_ddc_read_packet, build_ddc_write_packet, get_ddc_brightness, invalidate_ddc_cache,
    parse_ddc_vcp_reply, set_ddc_brightness,
};
pub use ffi::{CGDirectDisplayID, CGError, CGGammaValue, CGPoint, CGRect, CGSize};
pub use models::{
    AudioDeviceInfo, AudioSystemState, DisplayColorState, DisplayInfo, DisplaySystemState,
};
pub use ocr::{
    reap_idle_ocr_worker, recognize_text_blocks_from_png,
    recognize_text_blocks_from_png_in_process, recognize_text_from_png, run_ocr_worker_stdio_loop,
    OcrTextBlock,
};
pub use screenshot::{
    capture_all_displays_png, capture_all_displays_rgba8, capture_display_png,
    capture_display_rgba8, decode_png_bytes_to_rgba8, find_display_containing_point,
    get_display_at_mouse_cursor, get_mouse_cursor_position, CapturedDisplayRgba,
};
pub use selection_popup::{
    classify_selection_kind, hide_selection_popup, hide_selection_popup_if_outside,
    is_point_in_selection_popup, is_selection_popup_visible, try_show_selection_popup_at,
    SelectionKind,
};
pub use translate::{
    addon_directory, addon_model_path, cancel_translation_addon_download, clear_translation_cache,
    detect_text_language, get_translation_addon_download_progress, get_translation_capability,
    language_display_name, merge_wrapped_sentences, normalize_lang_code,
    open_macos_translation_language_settings, remove_translation_addon,
    should_auto_translate_blocks, should_skip_translation, start_translation_addon_download,
    translate_blocks_chunked, translate_region_png, AddonDownloadProgress, LiveTranslationResult,
    TranslatedBlock, TranslationCapabilityKind, TranslationCapabilityStatus, TranslationFailure,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_gamma_channels_bounds_and_warmth() {
        let (r, g, b) = compute_gamma_channels(1.0, 0.0);
        assert_eq!((r, g, b), (1.0, 1.0, 1.0));

        // High warmth reduces blue more than green while preserving red
        let (rw, gw, bw) = compute_gamma_channels(0.8, 0.5);
        assert!((rw - 0.8).abs() < 1e-4);
        assert!(gw < rw);
        assert!(bw < gw);

        // Extreme minimum clamping never blacks out the screen (< 0.15)
        let (r_min, g_min, b_min) = compute_gamma_channels(0.0, 1.0);
        assert!(r_min >= 0.15);
        assert!(g_min >= 0.10);
        assert!(b_min >= 0.05);
    }

    #[test]
    fn test_capture_twice() {
        let r1 = capture_all_displays_rgba8();
        println!("r1: {:?}", r1.as_ref().map(|v| v.len()));
        let r2 = capture_all_displays_rgba8();
        println!("r2: {:?}", r2.as_ref().map(|v| v.len()));
        let r3 = capture_all_displays_rgba8();
        println!("r3: {:?}", r3.as_ref().map(|v| v.len()));
    }

    #[test]
    fn test_classify_audio_device_types() {
        let (label, icon) = classify_audio_device("Thang's AirPods Pro", u32::from_be_bytes(*b"blut"));
        assert_eq!(label, "AirPods");
        assert_eq!(icon, "🎧");

        let (label2, icon2) = classify_audio_device("MacBook Pro Speakers", u32::from_be_bytes(*b"bltn"));
        assert_eq!(label2, "Loa ngoài MacBook");
        assert_eq!(icon2, "🔊");

        let (label3, icon3) = classify_audio_device("LG UltraFine 4K", u32::from_be_bytes(*b"dprt"));
        assert_eq!(label3, "Loa Màn hình");
        assert_eq!(icon3, "🖥️");

        let (label4, icon4) = classify_audio_device("FiiO K7 DAC", u32::from_be_bytes(*b"usb "));
        assert_eq!(label4, "USB Audio / DAC");
        assert_eq!(icon4, "🎛️");
    }

    #[test]
    fn test_find_display_containing_point_multi_monitor() {
        let displays = vec![
            DisplayInfo {
                id: 1,
                name: "Built-in".to_string(),
                width: 1512,
                height: 982,
                x: 0,
                y: 0,
                is_main: true,
                is_builtin: true,
                vendor_id: 1,
                model_id: 1,
                brightness: 1.0,
                software_dimming: 1.0,
                warmth: 0.0,
                supports_hardware_brightness: true,
                brightness_mode: "native".to_string(),
            },
            DisplayInfo {
                id: 2,
                name: "External".to_string(),
                width: 2560,
                height: 1440,
                x: 1512,
                y: 0,
                is_main: false,
                is_builtin: false,
                vendor_id: 2,
                model_id: 2,
                brightness: 0.8,
                software_dimming: 0.8,
                warmth: 0.2,
                supports_hardware_brightness: false,
                brightness_mode: "gamma".to_string(),
            },
        ];

        let d1 = find_display_containing_point(&displays, 500.0, 400.0);
        assert_eq!(d1.id, 1);

        let d2 = find_display_containing_point(&displays, 2000.0, 800.0);
        assert_eq!(d2.id, 2);

        // Out-of-bounds falls back to main display (id=1)
        let d_fallback = find_display_containing_point(&displays, -500.0, -500.0);
        assert_eq!(d_fallback.id, 1);
    }

    #[test]
    fn test_ddc_packets_color_picker_and_ocr_empty() {
        let wp = build_ddc_write_packet(0x10, 50);
        assert_eq!(wp[0], 0x84);
        assert_eq!(wp[2], 0x10);
        assert_eq!(wp[3], 0);
        assert_eq!(wp[4], 50);

        let rp = build_ddc_read_packet(0x10);
        assert_eq!(rp[0], 0x82);
        assert_eq!(rp[2], 0x10);

        let reply = [0x6E, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 100, 0x00, 64, 0x00];
        assert_eq!(parse_ddc_vcp_reply(&reply), Some((64, 100)));
        assert_eq!(parse_ddc_vcp_reply(&[0x6E, 0x88, 0x02, 0x01, 0, 0, 0, 100, 0, 50, 0]), None);

        let c = format_sampled_color(59, 130, 246);
        assert_eq!(c.hex, "#3B82F6");
        assert_eq!(c.rgb, "rgb(59, 130, 246)");

        let buf = [255u8, 0, 128, 255];
        let sampled = sample_rgba_pixel(&buf, 1, 1, 0, 0).unwrap();
        assert_eq!(sampled.hex, "#FF0080");

        assert!(recognize_text_from_png(&[]).is_err());
    }

    #[test]
    fn test_merge_wrapped_sentences_conservative_rules() {
        let blocks = vec![
            // Mid-sentence wrap -> should merge
            OcrTextBlock {
                text: "Select an area on screen to start".to_string(),
                x: 0.05,
                y: 0.10,
                w: 0.80,
                h: 0.05,
            },
            OcrTextBlock {
                text: "live translation right away.".to_string(),
                x: 0.05,
                y: 0.16,
                w: 0.55,
                h: 0.05,
            },
            // Line after sentence-ending '.' -> stays separate!
            OcrTextBlock {
                text: "Options:".to_string(),
                x: 0.05,
                y: 0.22,
                w: 0.30,
                h: 0.05,
            },
            // Bullet item after header ':' -> stays separate!
            OcrTextBlock {
                text: "• Fast batch mode".to_string(),
                x: 0.05,
                y: 0.28,
                w: 0.45,
                h: 0.05,
            },
        ];
        let merged = merge_wrapped_sentences(blocks, "en");
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].text, "Select an area on screen to start live translation right away.");
        assert_eq!(merged[1].text, "Options:");
        assert_eq!(merged[2].text, "• Fast batch mode");
    }

    #[test]
    fn test_should_skip_translation_rules() {
        // Empty, timestamps, pure numbers & punctuation
        assert!(should_skip_translation("", "ja"));
        assert!(should_skip_translation("   ", "en"));
        assert!(should_skip_translation("07:51", "ja"));
        assert!(should_skip_translation("12/17", "ja"));
        assert!(should_skip_translation("100%", "en"));
        assert!(should_skip_translation("--- ✓", "en"));

        // URLs, emails, paths
        assert!(should_skip_translation("https://github.com/boykhacthang", "en"));
        assert!(should_skip_translation("dev@example.com", "ja"));
        assert!(should_skip_translation("/usr/local/bin/tool", "en"));

        // Short numeric/ID/unit labels
        assert!(should_skip_translation("No.17:", "ja"));
        assert!(should_skip_translation("No.16、24:", "ja"));
        assert!(should_skip_translation("v2.3.6", "en"));
        assert!(should_skip_translation("500ms", "en"));

        // Short non-source-script labels inside CJK regions (JA, ZH-Hans, ZH-Hant)
        assert!(should_skip_translation("Truong Manh Dat", "ja"));
        assert!(should_skip_translation("catest-mail", "ja"));
        assert!(should_skip_translation("OK", "zh-Hans"));
        assert!(should_skip_translation("API", "zh-Hant"));

        // Real sentences MUST NOT be skipped
        assert!(!should_skip_translation("2 dogs ran fast", "en"));
        assert!(!should_skip_translation("Open Settings", "en"));
        assert!(!should_skip_translation("选择屏幕区域进行翻译", "zh-Hans"));
        assert!(!should_skip_translation("選擇螢幕區域進行翻譯", "zh-Hant"));
        assert_eq!(language_display_name("zh-Hans"), "中文 (简体)");
        assert_eq!(language_display_name("zh-Hant"), "中文 (繁體)");
        assert_eq!(language_display_name("zh-TW"), "中文 (繁體)");
        assert_eq!(language_display_name("zh-CN"), "中文 (简体)");
        assert!(!should_skip_translation(
            "ただし、catest-mail のAPIが500エラーを返していてテストできない状態みたいでした。",
            "ja"
        ));
        assert!(!should_skip_translation(
            "This longer English error description should still be translated properly.",
            "ja"
        ));
    }

    #[test]
    fn test_should_auto_translate_blocks_skips_same_language_and_non_text() {
        let mk = |lines: &[&str]| -> Vec<OcrTextBlock> {
            lines
                .iter()
                .enumerate()
                .map(|(i, s)| OcrTextBlock {
                    text: (*s).to_string(),
                    x: 0.05,
                    y: 0.1 * (i as f32 + 1.0),
                    w: 0.8,
                    h: 0.08,
                })
                .collect()
        };

        // Same language pairs must NOT auto-translate
        assert!(!should_auto_translate_blocks(
            &mk(&["Tự động dịch ngay sau khi kéo chọn vùng"]),
            "vi"
        ));
        assert!(!should_auto_translate_blocks(
            &mk(&["TÌM KIẾM", "BÁO CÁO"]),
            "vi"
        ));
        assert!(!should_auto_translate_blocks(
            &mk(&["Tự động dịch vùng"]),
            "vi-VN"
        ));
        assert!(!should_auto_translate_blocks(
            &mk(&["Open Settings and copy selected text"]),
            "en"
        ));
        assert!(!should_auto_translate_blocks(&mk(&["設定を開く"]), "ja"));
        assert!(!should_auto_translate_blocks(
            &mk(&["选择屏幕区域进行翻译"]),
            "zh-Hans"
        ));
        assert!(!should_auto_translate_blocks(
            &mk(&["選擇螢幕區域進行翻譯"]),
            "zh-Hant"
        ));

        // Empty or non-translatable tokens must NOT auto-translate
        assert!(!should_auto_translate_blocks(&[], "vi"));
        assert!(!should_auto_translate_blocks(
            &mk(&["07:51", "100%", "https://example.com"]),
            "vi"
        ));

        // Different language pairs with real text MUST auto-translate
        assert!(should_auto_translate_blocks(
            &mk(&["Open Settings", "Translate region live"]),
            "vi"
        ));
        assert!(should_auto_translate_blocks(
            &mk(&["Cài đặt hệ thống", "Tự động dịch"]),
            "en"
        ));
        assert!(should_auto_translate_blocks(&mk(&["設定を開く"]), "vi"));
        assert!(should_auto_translate_blocks(
            &mk(&["选择屏幕区域进行翻译"]),
            "zh-Hant"
        ));
    }

    #[test]
    fn test_normalize_lang_code_regional_and_underscores() {
        assert_eq!(normalize_lang_code("en_GB"), "en");
        assert_eq!(normalize_lang_code("en-US"), "en");
        assert_eq!(normalize_lang_code("vi_VN"), "vi");
        assert_eq!(normalize_lang_code("zh_Hant_HK"), "zh-Hant");
        assert_eq!(normalize_lang_code("zh_Hans_CN"), "zh-Hans");
        clear_translation_cache();
    }
}

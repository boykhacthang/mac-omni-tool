use core_display::{
    clear_translation_cache, get_translation_capability, translate_blocks_chunked, OcrTextBlock,
    TranslationCapabilityKind,
};

fn block(text: &str, y: f32) -> OcrTextBlock {
    OcrTextBlock {
        text: text.to_string(),
        x: 0.05,
        y,
        w: 0.85,
        h: 0.08,
    }
}

fn main() {
    let on_main = unsafe { libc::pthread_main_np() != 0 };
    assert!(
        on_main,
        "live_translate_e2e requires harness = false so Apple Translation XPC runs on the main thread"
    );

    let cap = get_translation_capability("vi");
    if cap.kind != TranslationCapabilityKind::ReadyOffline {
        println!(
            "[live_translate_e2e] skipped: capability={:?} (macOS {}, target={})",
            cap.kind, cap.macos_major, cap.target_lang
        );
        return;
    }
    println!(
        "[live_translate_e2e] capability={:?} macOS={} target={} installed_sources={:?}",
        cap.kind, cap.macos_major, cap.target_lang, cap.installed_sources
    );
    assert!(
        cap.installed_sources.iter().any(|s| s == "en"),
        "expected 'en' in installed_sources for target 'vi', got {:?}",
        cap.installed_sources
    );

    // Exercise 6 lines across 2 sequential chunks (4 + 2) to verify warm session reuse and callbacks.
    let en_blocks = vec![
        block("Snap windows to top or bottom half", 0.05),
        block("Open Settings", 0.16),
        block("Copy selected text", 0.27),
        block("Close this window", 0.38),
        block("Translate region live", 0.49),
        block("Done and verified", 0.60),
    ];

    let mut progress_calls = 0usize;
    let en_res = translate_blocks_chunked(
        en_blocks,
        "vi",
        false,
        4,
        || false,
        |partial, done, total| {
            progress_calls += 1;
            println!(
                "[live_translate_e2e] EN->VI progress chunk #{}: {}/{} ({} blocks)",
                progress_calls,
                done,
                total,
                partial.blocks.len()
            );
        },
    )
    .expect("EN->VI live_translate_e2e must succeed without Unable to Translate");

    assert_eq!(
        progress_calls, 7,
        "expected 1 initial + 6 per-line streaming progress callbacks"
    );
    assert_eq!(en_res.source_lang, "en");
    assert_eq!(en_res.target_lang, "vi");
    assert_eq!(en_res.blocks.len(), 6);
    for (i, b) in en_res.blocks.iter().enumerate() {
        assert!(
            !b.translated.trim().is_empty(),
            "EN->VI block {} translated text should not be empty",
            i
        );
        println!("[live_translate_e2e] EN->VI [{}]: {:?} -> {:?}", i, b.original, b.translated);
    }

    // Mix pass-through metadata ("Truong Manh Dat", "No.17:", "07:51") + duplicate "設定を開く" cells;
    // expected callbacks: 1 initial (3/6 skipped) + 2 unique JA calls (4/6, then deduplicated 6/6).
    let ja_blocks = vec![
        block("Truong Manh Dat", 0.05),
        block("再診断の回答きました。", 0.18),
        block("No.17:", 0.30),
        block("設定を開く", 0.42),
        block("設定を開く", 0.54),
        block("07:51", 0.66),
    ];
    let mut ja_progress_calls = 0usize;
    let ja_res = translate_blocks_chunked(
        ja_blocks,
        "vi",
        false,
        4,
        || false,
        |partial, done, total| {
            ja_progress_calls += 1;
            println!(
                "[live_translate_e2e] JA->VI stream #{}: {}/{} ({} blocks)",
                ja_progress_calls,
                done,
                total,
                partial.blocks.len()
            );
        },
    )
    .expect("JA->VI live_translate_e2e must succeed");

    assert_eq!(
        ja_progress_calls, 3,
        "expected 1 initial + 2 unique streamed JA lines (3 pass-through + 1 duplicate saved)"
    );
    assert_eq!(ja_res.source_lang, "ja");
    assert_eq!(ja_res.target_lang, "vi");
    assert_eq!(ja_res.blocks.len(), 6);
    assert_eq!(ja_res.blocks[0].translated, "Truong Manh Dat");
    assert_eq!(ja_res.blocks[2].translated, "No.17:");
    assert_eq!(ja_res.blocks[5].translated, "07:51");
    assert_eq!(ja_res.blocks[3].translated, ja_res.blocks[4].translated);
    for &idx in &[1usize, 3usize, 4usize] {
        let b = &ja_res.blocks[idx];
        assert!(
            !b.translated.trim().is_empty() && b.translated != b.original,
            "JA->VI block {} should translate cleanly: {:?}",
            idx,
            b
        );
    }
    for (i, b) in ja_res.blocks.iter().enumerate() {
        println!("[live_translate_e2e] JA->VI [{}]: {:?} -> {:?}", i, b.original, b.translated);
    }

    // Simplified Chinese (zh-Hans) -> Vietnamese
    let zh_hans_res = translate_blocks_chunked(
        vec![block("选择屏幕区域进行实时翻译", 0.1)],
        "vi",
        false,
        4,
        || false,
        |_, _, _| {},
    )
    .expect("zh-Hans -> vi must succeed");
    assert_eq!(zh_hans_res.source_lang, "zh-Hans");
    assert_eq!(zh_hans_res.target_lang, "vi");
    assert!(!zh_hans_res.blocks[0].translated.trim().is_empty());
    assert_ne!(zh_hans_res.blocks[0].translated, zh_hans_res.blocks[0].original);
    println!(
        "[live_translate_e2e] ZH-Hans->VI: {:?} -> {:?}",
        zh_hans_res.blocks[0].original, zh_hans_res.blocks[0].translated
    );

    // Traditional Chinese (zh-Hant) -> Vietnamese
    let zh_hant_res = translate_blocks_chunked(
        vec![block("選擇螢幕區域進行即時翻譯", 0.1)],
        "vi",
        false,
        4,
        || false,
        |_, _, _| {},
    )
    .expect("zh-Hant -> vi must succeed");
    assert_eq!(zh_hant_res.source_lang, "zh-Hant");
    assert_eq!(zh_hant_res.target_lang, "vi");
    assert!(!zh_hant_res.blocks[0].translated.trim().is_empty());
    assert_ne!(zh_hant_res.blocks[0].translated, zh_hant_res.blocks[0].original);
    println!(
        "[live_translate_e2e] ZH-Hant->VI: {:?} -> {:?}",
        zh_hant_res.blocks[0].original, zh_hant_res.blocks[0].translated
    );

    // English -> Simplified & Traditional Chinese
    let en_to_hans = translate_blocks_chunked(
        vec![block("Open Settings and translate screen", 0.1)],
        "zh-Hans",
        false,
        4,
        || false,
        |_, _, _| {},
    )
    .expect("en -> zh-Hans must succeed");
    assert_eq!(en_to_hans.target_lang, "zh-Hans");
    assert!(!en_to_hans.blocks[0].translated.trim().is_empty());
    println!("[live_translate_e2e] EN->ZH-Hans: {:?}", en_to_hans.blocks[0].translated);

    let en_to_hant = translate_blocks_chunked(
        vec![block("Open Settings and translate screen", 0.1)],
        "zh-Hant",
        false,
        4,
        || false,
        |_, _, _| {},
    )
    .expect("en -> zh-Hant must succeed");
    assert_eq!(en_to_hant.target_lang, "zh-Hant");
    assert!(!en_to_hant.blocks[0].translated.trim().is_empty());
    println!("[live_translate_e2e] EN->ZH-Hant: {:?}", en_to_hant.blocks[0].translated);

    // Simplified <-> Traditional Chinese offline conversion
    let hans_to_hant = translate_blocks_chunked(
        vec![block("选择屏幕区域进行翻译", 0.1)],
        "zh-Hant",
        false,
        4,
        || false,
        |_, _, _| {},
    )
    .expect("zh-Hans -> zh-Hant must succeed");
    assert_eq!(hans_to_hant.source_lang, "zh-Hans");
    assert_eq!(hans_to_hant.target_lang, "zh-Hant");
    assert_ne!(hans_to_hant.blocks[0].translated, hans_to_hant.blocks[0].original);
    println!(
        "[live_translate_e2e] ZH-Hans->ZH-Hant: {:?} -> {:?}",
        hans_to_hant.blocks[0].original, hans_to_hant.blocks[0].translated
    );

    let hant_to_hans = translate_blocks_chunked(
        vec![block("選擇螢幕區域進行翻譯", 0.1)],
        "zh-Hans",
        false,
        4,
        || false,
        |_, _, _| {},
    )
    .expect("zh-Hant -> zh-Hans must succeed");
    assert_eq!(hant_to_hans.source_lang, "zh-Hant");
    assert_eq!(hant_to_hans.target_lang, "zh-Hans");
    assert_ne!(hant_to_hans.blocks[0].translated, hant_to_hans.blocks[0].original);
    println!(
        "[live_translate_e2e] ZH-Hant->ZH-Hans: {:?} -> {:?}",
        hant_to_hans.blocks[0].original, hant_to_hans.blocks[0].translated
    );

    // Clearing Swift translation cache should cleanly re-resolve and translate EN->VI
    clear_translation_cache();
    let en_after_clear = translate_blocks_chunked(
        vec![block("Open Settings", 0.1)],
        "vi",
        false,
        4,
        || false,
        |_, _, _| {},
    )
    .expect("EN->VI after clear_translation_cache must succeed");
    assert_eq!(en_after_clear.source_lang, "en");
    assert_eq!(en_after_clear.target_lang, "vi");
    assert!(!en_after_clear.blocks[0].translated.trim().is_empty());
    println!(
        "[live_translate_e2e] EN->VI after cache clear: {:?} -> {:?}",
        en_after_clear.blocks[0].original, en_after_clear.blocks[0].translated
    );

    println!("[live_translate_e2e] PASSED");
}

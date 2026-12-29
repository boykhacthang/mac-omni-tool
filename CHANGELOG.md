# Changelog

All notable changes to **Mac Omni Tool** (Apple Silicon `arm64`) are documented in this file.

## [2.5.4] - 2026-12-29

### Added & Improved
- **Cross-Display Left/Right Window Snapping (`core-window`, `tiling.rs`, `macos_window.rs`)**:
  - Pressing the `right_half` shortcut while a window is already snapped to the right half of a monitor now steps seamlessly to the left half of the adjacent monitor on the right (and pressing `left_half` at the left half steps back to the right half of the adjacent monitor on the left), clamping cleanly at physical outer monitor edges.
  - Added spatial horizontal neighbor resolution (`find_adjacent_horizontal_display`) independent of `NSScreen.screens` ordering (supporting negative-X left external monitors, 3+ displays, and ignoring vertically stacked monitors).
  - Added `WindowSnapResult`, `compute_snap_for_window_on_visible_displays`, and post-snap `LAST_SNAP_STATES` tracking (with Terminal cell-rounding tolerance and min-width clamp handling), scoped strictly to keyboard shortcuts so mouse edge-snap drops stay on the target display.
  - Extended `snap_nswindow_directly` in `src/macos_window.rs` (`LAST_OWN_WINDOW_SNAP`, Cocoa ↔ CoreGraphics conversion) so `MacOmniTool`'s own window steps across displays identically.
  - Added comprehensive unit test suite `test_cross_display_left_right_half_stepping` in `crates/core-window/src/lib.rs`.

---

## [2.5.3] - 2026-12-22

### Fixed & Improved
- **macOS 26 Offline Translation Regional Variant Resolution (`core-display`, `translate_bridge.swift`, `translate.rs`)**:
  - Resolved concrete `Locale.Language` pairs directly from `LanguageAvailability().supportedLanguages` instead of bare regionless codes (`"en"` silently expanding to `en-Latn-US` only), automatically matching installed regional packs (`en-US`, `en-GB`, `en-AU`, `en-CA`, `en-SG`, `en-IN`, `en-IE`, `en-NZ`, `en-ZA`, `zh-Hant-TW`, `zh-Hant-HK`, `vi-Latn-VN`, etc., prioritizing the user's current `Locale.current.language`).
  - Added `TranslationSession.isReady` probing, typed `TranslationError` classification (`notInstalled`, `unsupportedLanguagePairing`, `unsupportedSourceLanguage`, `unsupportedTargetLanguage`), and automatic cache eviction + regional candidate retry before reporting a missing pack, plus `stderr` diagnostics on failure.
  - Normalized underscore locale codes (e.g., `en_GB`, `vi_VN`, `zh_Hant_HK`) in both Swift (`normalizeIsoLang`) and Rust (`normalize_lang_code`).
- **Eliminated Permanent Negative Availability Caching (`translate_bridge.swift`, `translate.rs`, `dashboard.rs`)**:
  - Replaced permanent negative `cachedAvailability` entries and the retained `sharedLangAvailabilityBox` singleton with a positive-only, idle-TTL-evicted `cachedResolvedPairs` cache and fresh `LanguageAvailability()` queries for uncached and capability checks.
  - Added `clear_translation_cache()` (`omni_swift_clear_translation_cache`) and wired it into `open_macos_translation_language_settings()` and `Dashboard::invalidate_translation_capability_cache()` so newly downloaded macOS language packs and Settings `🔄` refreshes take effect immediately without restarting the app.
- **Accurate Installed Language Pack Status in Settings (`translate_bridge.swift`, `translate.rs`, `tab_settings.rs`)**:
  - Stopped counting ICU `zh-Hans ↔ zh-Hant` script conversion as an installed Apple Translation pack in capability checks.
  - Added `omni_swift_translation_capability_detail` and `TranslationCapabilityStatus.installed_sources` so Settings displays the actual installed source pairs (e.g., `macOS 26 • Offline (EN, JA, ZH-S, ZH-T, KO → VI)`) and surfaces the **Open Language Settings** button whenever the primary source pack (`EN` or `VI`) is missing.

---

## [2.5.2] - 2026-12-18

### Performance & Memory Optimization
- **Metal `CAMetalLayer` & `IOSurface` Leak Fix (`macos_window.rs`, `gpu_ui/mod.rs`, `main.rs`)**:
  - Pre-installed a balanced retain-count (`retainCount == 1`) `CAMetalLayer` before `wgpu::Instance::create_surface` (eliminating `wgpu-hal 22.0.0`'s `+1` `[CAMetalLayer new]` retain leak), and swapped to a lightweight empty `CALayer` + `CATransaction::flush` on hide after `device.poll(Maintain::Wait)`.
  - Disabled 4x MSAA on fullscreen screenshot overlays (~128 MB peak GPU memory savings), reused parked screenshot `NSWindow`s instead of clearing/recreating them, and discarded mid-capture screenshot frames cleanly if canceled before reveal.
  - Idle `IOSurface` footprint drops from ~640 MB to `0 KB`.
- **`CGEventTap` & Background Thread AutoreleasePool Draining (`core-input`, `main.rs`, `menubar.rs`)**:
  - Replaced `CFRunLoopRun()` with chunked `CFRunLoopRunInMode` inside `@autoreleasepool` scopes, wrapped `event_tap_callback`, `omni-input-state-cache`, `smooth_scroll`, `edge_snap`, and `menubar-status-ticker` in autorelease pools, cached a persistent `CGEventSourceRef`, deferred Edge Snap drag preview worker spawning until actual mouse drag, and deduplicated `NSStatusBarButton` title updates to stop `CFData` (~89 MB) and KVO churn.
- **Zero-Copy `mmap` System Fonts & Lean Clipboard SQLite Pagination (`gpu_ui/mod.rs`, `core-clipboard`)**:
  - Mapped system Vietnamese/CJK fonts (`Arial Unicode.ttf`, `PingFang`, `SFNS`) via read-only `libc::mmap` (`FontData::from_static`, `0 KB` dirty heap vs ~24.8 MB previously).
  - Pushed `WHERE`/`LIMIT`/`OFFSET` into SQLite and omitted `full_text` from paginated display queries, loading `full_text` on demand via `get_clipboard_item_by_id`.
- **Idle-Reclaimed Offline OCR Subprocess & Translation Cache (`core-display`, `translate_bridge.swift`, `main.rs`)**:
  - Dispatched Vision OCR in the main binary to a warm `--ocr-worker` subprocess that self-terminates after 75s idle (reclaiming ~30.5 MB of `Vision`/`Espresso` Neural Engine memory, with non-blocking zombie reaping and seamless in-process fallback) and reused a TTL-cached `LanguageAvailability` singleton in Swift.
- **Measured Impact**: Background/idle physical footprint reduced from **~793 MB** (peak **1.3 GB**) to **~21–55 MB** (peak **~335–380 MB**) on Apple Silicon.

---

## [2.5.1] - 2026-12-15

### Changed & Fixed
- **Smart Auto-Translate Same-Language Skip (`core-display`, `screenshot.rs`)**:
  - Added `should_auto_translate_blocks` and separated `start_live_translate_auto` from manual translation so enabling "Auto-translate immediately after dragging selection" runs OCR & language detection silently and skips opening the translation overlay/HUD whenever the detected source language already matches the target language (e.g., Vietnamese → Vietnamese, English → English, Japanese → Japanese, Simplified/Traditional Chinese matching) or when the selection contains no translatable text (empty/numbers/timestamps/URLs).
  - Session OCR caching is preserved so manually clicking Translate (`Cmd+T`) still opens immediately to switch target languages.
- **Uppercase Vietnamese Language Detection (`translate_bridge.swift`, `translate.rs`)**:
  - Normalized text to lowercase before checking Vietnamese diacritics in `omni_swift_detect_lang` and `detect_text_language` so ALL-CAPS Vietnamese headings (e.g., `TÌM KIẾM`, `BÁO CÁO`) are accurately recognized as `vi`.

---

## [2.5.0] - 2026-12-10

### Added
- **Quick Selection Action Bar (`core-display`, `selection_popup.swift`, `core-input`, `src/main.rs`)**:
  - Compact native Cocoa `.nonactivatingPanel` floating toolbar displayed right above highlighted text in any macOS app (`selection_popup_enabled`).
  - Actions: `Copy`, `Cut` & `Paste Plain Text` (when editable), `Open URL` & `Send Email` smart detection, `Web Search` (preferring Chrome with automatic fallback to the system default browser via `selection_popup_prefer_chrome`), `Open Maps`, `Aa` expandable mini-drawer (word/character count + `UPPER` / `lower` / `Title` case transforms), instant offline currency/temperature/unit/timezone conversion badge with 1-click copy, and expandable inline streaming offline Translate drawer (`VI | EN | JA | ZH-S | ZH-T`).
  - Off-main-thread Accessibility reader (`80ms` AX messaging timeout) plus safe Tier-2 `Cmd+C` + immediate pasteboard restore fallback (suppressing Clipboard History recording via `set_pasteboard_capture_suppressed`) so browsers and cross-platform apps work reliably without UI stalls.
  - Configurable Excluded Apps (Bundle ID + running app picker) in Settings, plus tightened Edge Snap titlebar/drag guards (`started_in_titlebar`, `was_recent_window_drag_within_ms`) so normal text selection drags never trigger Edge Snap previews.
- **Global Paste as Plain Text (`core-clipboard`, `core-input`, `tab_settings.rs`)**:
  - Added global hotkey **`Cmd+Shift+Option+V`** (`paste_plain_text_enabled` / `paste_plain_text_shortcut`) that strips rich fonts, colors, background highlights, and HTML formatting before pasting via `strip_pasteboard_to_plain_text`.
- **Live Region Translation & Screenshot HUD Upgrades (`core-display`, `screenshot.rs`, `translate_bridge.swift`)**:
  - Added **Simplified Chinese (`zh-Hans` / `ZH-S`)** and **Traditional Chinese (`zh-Hant` / `ZH-T`)** detection and translation (including instant offline ICU `StringTransform` conversion between `zh-Hans` ↔ `zh-Hant` and on-demand CJK font loading).
  - Added **`🖼️ Copy ảnh dịch`** (`rasterize_translated_png`) to copy a WYSIWYG annotated PNG with live translated overlays (respecting per-line show/hide toggles), and redesigned the Live Translation HUD bar into a clean 2-row layout.
- **Scalable Single-File-Per-Language i18n (`locales/*.json`, `build.rs`, `src/i18n.rs`)**:
  - Replaced hardcoded `tr(en, vi)` calls (`711` call sites), `tf(...)` dynamic strings, Edge Snap labels, and Swift selection-popup strings with a single semantic-key JSON catalog per language (`locales/en.json`, `locales/vi.json`, `704` keys), auto-discovered at build time by `build.rs`.
  - Dynamic language selectors across Dashboard, Settings, and Menu Bar Popover, automatic CJK font activation for CJK UI locales, and automated key/placeholder parity unit tests (`i18n::tests`).

### Changed
- **UI String Cleanup**: Removed third-party/example app names from user-visible labels, tooltips, and descriptions across Settings, Mouse Tab, and the Quick Selection Action Bar.

---

## [2.4.0] - 2026-12-10

### Added
- **Live Region Translation (`core-display`, `screenshot.rs`, `translate_bridge.swift`)**:
  - Offline region translation on macOS 26+ powered by Apple `Translation.framework` (`-weak_framework Translation`) with automatic language detection (`NaturalLanguage.framework` + CJK/Vietnamese script heuristics) and optional GGUF add-on fallback (`HY-MT1.5-1.8B`) for older macOS versions.
  - Per-line streaming via `TranslationSession.translate(batch:)` and `omni_swift_translate_stream` C callback with immediate `winit` redraw wakeup (`AppUserEvent::RequestScreenshotRedraw`).
  - Conservative pass-through filter (`should_skip_translation`) for timestamps, numbers/symbols, URLs/emails/paths, short IDs (`No.17:`), and short non-source labels inside CJK regions, plus exact-string table deduplication.
  - 2-minute (`120s`) idle TTL eviction on cached `TranslationSession` handles so macOS reclaims translation model RAM when idle.
  - Interactive screenshot overlay controls: in-place (`📌 Tại chỗ`) with auto-fit font sizing & 2D collision avoidance, `A-`/`A+` font scaling, opt-in `¶ Gộp câu` paragraph merge, `VI | EN | JA` quick target switcher, `📄 Khung chữ` panel, `📋 Copy`, `Cmd+T` shortcut, auto-translate on capture setting, per-session result cache (`hide_translate_overlay`), and click-to-toggle on individual translated line boxes with `👁 Hiện tất cả`.
- **Window Tiling & Native Cocoa Edge-Snap Preview (`core-window`, `macos_window.rs`, `core-input`)**:
  - Added `top_half` and `bottom_half` screen edge snap zones alongside left/right halves, maximize, and corners.
  - Added pure native Cocoa Ghost Preview (`NSWindow` level 25 borderless click-through wireframe overlay, 0 MB Metal VRAM) showing exact target bounds across monitors before mouse release.
  - Added Undo / Restore Previous Window Size (`restore_previous_window_rect`).
- **Display, OCR, Color Picker, Clipboard & Cleaner Upgrades**:
  - Multi-language offline Apple `Vision.framework` OCR (`vi-VT`, `en-US`, `ja-JP`, `zh-Hans`, `zh-Hant`, `ko-KR`) with bounding boxes (`Cmd+E`).
  - Screen Color Picker / Eyedropper (`I` / Menu Bar Popover) with magnified 7×7 pixel loupe.
  - Apple Silicon DDC/CI (`IOAVService` I2C) external monitor hardware brightness + Menu Bar Keep Awake / Caffeine (`15m` / `1h` / `∞`).
  - Clipboard privacy protections: auto-skip password managers, customizable Excluded Apps (Bundle ID), accurate frontmost `source_app`, and configurable auto-retention (`Never / 7 / 30 / 90 days`).
  - Native macOS Trash support via `NSFileManager.trashItemAtURL` (supports external volumes & Finder Put Back).
  - JSON Configuration Export / Import backup (`src/config_io.rs`).

### Changed & Optimized
- Migrated all live screenshots & workspace builds to Apple Silicon (`arm64`) Pure Rust + Metal GPU (`egui` + `wgpu`) architecture (`~50 MB RAM`).
- Replaced batch-4 translation stalls with progressive per-line streaming and skipped rendering dark boxes over unchanged pass-through tokens in overlay mode.

### Fixed
- **Multi-Monitor & Background Edge Snap**: Tracked exact `CGWindowID` under the cursor (`CGWindowListCopyWindowInfo` + `AXWindows` bounds matching) and temporarily toggled `AXEnhancedUserInterface` around double-pass `AXPosition`/`AXSize` so unfocused background windows and multi-window apps snap reliably across dual monitors.
- **Permissions Reset & `CGEventTap` Recovery (`core-window`, `core-input`)**: Fixed `↺ Reset Quyền` to unconditionally reset `Accessibility` and `ScreenCapture` TCC grants with async feedback and automatic recreation of disabled/stale `CGEventTap` runloops.
- **Auto-Updater Security (`src/updater.rs`)**: Made SHA-256 verification mandatory even when falling back from `latest.json` to the GitHub Releases API (fetching `SHA256SUMS.txt` when needed).

### Removed
- Removed legacy WebView HTML/CSS/JS frontend files (`ui/`, `src/rpc.rs`, `src/ui_assets.rs`).
- Pruned older `releases/v2.3.4/` installer artifacts (retaining `v2.3.6` alongside `v2.4.0`).

---

## [2.3.6] - 2026-12-09

### Fixed
- Fixed Dashboard occasionally opening at 2x scale with pixelated text on Retina displays when reopened from the Menu Bar popup.
- Aligned Hardware header ComboBox controls (`3s / Top`) with adjacent Auto and Refresh buttons.
- Fixed the auto-updater helper script to run detached, wait for old PID exit, and reliably relaunch the updated `.app`.

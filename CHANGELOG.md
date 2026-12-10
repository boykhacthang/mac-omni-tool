# Changelog

All notable changes to **Mac Omni Tool** (Apple Silicon `arm64`) are documented in this file.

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

# 🛠️ Mac Omni Tool — All-in-One Native macOS Utility (Free Community Edition)

> 🌐 **Language / Ngôn ngữ**: **[🇬🇧 English](README.md)** | [🇻🇳 Tiếng Việt](README.vi.md)

[![Edition](https://img.shields.io/badge/Edition-Free_Community-10b981?style=flat-square)](#)
[![Version](https://img.shields.io/badge/Version-2.5.4-3b82f6?style=flat-square)](#)
[![License: MIT](https://img.shields.io/badge/License-MIT-f59e0b?style=flat-square)](LICENSE)
[![Platform](https://img.shields.io/badge/macOS-Apple_Silicon_(arm64)-000000?style=flat-square&logo=apple)](#)
[![Built with Rust](https://img.shields.io/badge/Built_with-Rust-dea584?style=flat-square&logo=rust)](#)
[![Author](https://img.shields.io/badge/Author-boykhacthang-8b5cf6?style=flat-square)](https://github.com/boykhacthang/mac-omni-tool)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support_me_on_Ko--fi-72a4f2?style=flat-square&logo=ko-fi&logoColor=white)](https://ko-fi.com/I1R72A1475)

**Mac Omni Tool** is a **100% Free & Open-Source Community Edition** All-in-One system utility for macOS (**Apple Silicon M1/M2/M3/M4 — arm64**), authored by **[boykhacthang](https://github.com/boykhacthang/mac-omni-tool)**. Built natively in **Pure Rust** with a Metal GPU UI (`egui` + `wgpu`) and direct FFI bindings to Apple frameworks (`IOKit`, `CoreGraphics`, `DisplayServices`, `CoreAudio`, `Vision`, `Carbon`, `ApplicationServices`, `AppKit`), it replaces 7+ paid macOS utilities in a single self-contained `.app` bundle (~50 MB RAM).

---

## 📥 Direct Download — Pre-built macOS Installers (No Build Required)

You can download the pre-built **`.dmg` Installer** or **`.zip` App Bundle** directly without installing Rust or building from source:

| Version | Status | 💿 macOS `.dmg` Installer | 🗜️ macOS `.zip` Portable | 📋 Release Page |
| :--- | :--- | :--- | :--- | :--- |
| **v2.5.4** | 🌟 **Latest Stable** | [**⬇️ Download `MacOmniTool-v2.5.4-Installer.dmg`**](https://github.com/boykhacthang/mac-omni-tool/raw/main/releases/v2.5.4/MacOmniTool-v2.5.4-Installer.dmg) | [**⬇️ Download `MacOmniTool-v2.5.4-macOS.zip`**](https://github.com/boykhacthang/mac-omni-tool/raw/main/releases/v2.5.4/MacOmniTool-v2.5.4-macOS.zip) | [GitHub Release v2.5.4](https://github.com/boykhacthang/mac-omni-tool/releases/tag/v2.5.4) |
| **v2.5.3** | 📦 **Previous Stable** | [**⬇️ Download `MacOmniTool-v2.5.3-Installer.dmg`**](https://github.com/boykhacthang/mac-omni-tool/raw/main/releases/v2.5.3/MacOmniTool-v2.5.3-Installer.dmg) | [**⬇️ Download `MacOmniTool-v2.5.3-macOS.zip`**](https://github.com/boykhacthang/mac-omni-tool/raw/main/releases/v2.5.3/MacOmniTool-v2.5.3-macOS.zip) | [GitHub Release v2.5.3](https://github.com/boykhacthang/mac-omni-tool/releases/tag/v2.5.3) |
| **v2.5.2** | 📦 **Archive** | [**⬇️ Download `MacOmniTool-v2.5.2-Installer.dmg`**](https://github.com/boykhacthang/mac-omni-tool/raw/main/releases/v2.5.2/MacOmniTool-v2.5.2-Installer.dmg) | [**⬇️ Download `MacOmniTool-v2.5.2-macOS.zip`**](https://github.com/boykhacthang/mac-omni-tool/raw/main/releases/v2.5.2/MacOmniTool-v2.5.2-macOS.zip) | [GitHub Release v2.5.2](https://github.com/boykhacthang/mac-omni-tool/releases/tag/v2.5.2) |

### ⚡ Quick Installation Steps (30 Seconds)
1. Download **`MacOmniTool-v2.5.4-Installer.dmg`** above and double-click to open it.
2. Drag **`MacOmniTool.app`** into the **`Applications`** folder.
3. **First Launch on a New Mac (Gatekeeper Bypass)**: Because this is a free community open-source app without a paid \$99/year Apple Developer notarization certificate, double-click **`Mo-Khoa-App-Tren-May-Moi.command`** inside the `.dmg` (or run the command below in Terminal once):
   ```bash
   xattr -cr /Applications/MacOmniTool.app && open /Applications/MacOmniTool.app
   ```

### 🔔 User-Controlled Update Notifications & Confirmation
- **For Users (Notify Only — Never Auto-Updates Without Confirmation)**:
  - `Mac Omni Tool` checks [`releases/latest.json`](https://raw.githubusercontent.com/boykhacthang/mac-omni-tool/main/releases/latest.json) on startup (or manually via **` -> Mac Omni Tool -> Check for Updates…`** or **`Settings -> Check for Updates`**) and **only displays a non-intrusive notification banner** when a new version is available.
  - The app **never updates itself automatically in the background**. You can review the release notes and choose to **Update Now** (with an explicit confirmation step that verifies the **SHA-256** checksum, replaces `/Applications/MacOmniTool.app`, and restarts), **Download `.dmg` Manually**, **Remind Me Later**, or **Skip Version**.
- **For Maintainers (1-Command Release Publishing)**:
  - Whenever you release a new version (e.g., `2.1.0`), simply run:
    ```bash
    ./publish_release.sh 2.1.0 "Added new features and bug fixes"
    ```
  - This single command automatically updates `Cargo.toml`, compiles the release `.app`, packages the `.dmg` & `.zip` into `releases/v2.2.0/`, computes SHA-256 hashes, updates `releases/latest.json`, commits, tags `v2.2.0`, and pushes everything to GitHub so all client machines receive the update notification immediately.

---

## 🚀 Feature Evolution Across 2 Versions (`v1.0` & `v2.0`)

### 🌟 Version 1.0 — Core All-in-One Foundation
Version 1.0 established the core native macOS utility suite:
1. **☀️ Display, DDC/CI, Keep Awake & Color Control (`core-display`)**:
   - Hardware brightness control (`DisplayServices` / `CoreDisplay`) for Apple displays plus real **Apple Silicon DDC/CI (`IOAVService` I2C)** hardware brightness for external monitors.
   - Software Gamma LUT extra dimming (15%–100%) and blue-light warmth filter for night eye protection, plus **Keep Awake (Caffeine)** (`15m` / `1h` / `∞`) in the Menu Bar Popover via `IOPMAssertionCreateWithName`.
   - Instant one-click switching for **macOS System Light/Dark Mode** and **App Light/Dark Theme**.
2. **🔊 Fast Audio & AirPods Switcher (`CoreAudio`)**:
   - Master volume control, quick volume presets (`25% / 50% / 75% / 100%`), mute toggle, and instant switching between **AirPods, MacBook Speakers, Bluetooth/Wired Headphones, USB DAC, and Display Audio**, plus Input Microphone selection.
3. **🌡️ Hardware & Sensor Monitor (`core-monitor`)**:
   - Direct Apple Silicon & Intel thermal sensors (`IOHIDEventSystemClient`: CPU SoC, GPU, Battery/PMU), CPU/RAM/SSD usage, live network RX/TX bandwidth, and native macOS Menu Bar live status item (`❖ 45°C • 8.2%`) with a quick dropdown Popover.
4. **📋 1,000-Item Clipboard Manager & Privacy (`core-clipboard`)**:
   - Persistent SQLite WAL history (`~/Library/Application Support/MacOmniTool/`) storing up to **1,000 items** (full text + PNG images), item pinning, search & category filters, configurable pagination (`15 / 25 / 50` per page), and a quick left-edge drawer (`Cmd+Shift+V`).
   - Automatically skips password managers (`ConcealedType`, `TransientType`, `AutoGeneratedType`), supports customizable **Excluded Apps** (Bundle ID), records real frontmost `source_app`, and offers configurable auto-retention (`Never / 7 / 30 / 90 days`).
5. **📐 Window Tiling, Drag-to-Edge Snap & Alt-Tab (`core-window`)**:
   - **14 customizable window snapping layouts** (Halves, Quarters, 2/3 & 1/3 Splits, Center 75%, Maximize, Move to Next Display, and **Undo/Restore Previous Size**) respecting `NSScreen.visibleFrame` (Dock & Notch).
   - **Drag-to-Screen-Edge Snapping** (drag window titlebar to edges/corners) and **Windows-style Alt-Tab (`Cmd+Tab`)** overlay showing live window thumbnails (`CGWindowListCreateImage`).
6. **🧹 System Cleaner, Native Trash & App Uninstaller (`core-cleaner`)**:
   - Scans & cleans user/system caches (`~/Library/Caches`, Logs, Xcode DerivedData, Cargo/npm caches), moves items via native macOS **`NSFileManager.trashItemAtURL`** (supporting external `/Volumes` & Finder Put Back), empties macOS Trash (`~/.Trash`), uninstalls `.app` bundles with `~/Library` leftovers, and scans large files.
7. **🖱️ Mouse Chord & Finder Cut/Paste (`core-input`)**:
   - Simultaneous **Left + Right Mouse Click** (or `F3` key) to trigger Mission Control, App Exposé, Show Desktop, or Launchpad.
   - True **Finder Cut & Paste (`Cmd+X` -> `Cmd+V`)** to move files directly in macOS Finder.

---

### 🔥 Version 2.0 — Modular Architecture, External Mouse & 120Hz Smooth Scroll, Multi-Monitor Screenshot, i18n & Zero-Leak Engine
Version 2.0 is a complete architectural and feature upgrade engineered for production stability and community extensibility:
1. **🌐 Multi-Language Support (`i18n` — English & Vietnamese)**:
   - Instant language switcher across the Dashboard Sidebar, Displays screen, Settings screen, and Menu Bar Popover (`src/i18n.rs`).
2. **📸 3-Mode Multi-Monitor Screenshot, Vision OCR & Color Picker**:
   - **Mode 1 (`Cmd+Shift+0`) — Multi-Monitor Region Capture**: Interactive selection and annotation overlays across all connected monitors simultaneously.
   - **Mode 2 (`Cmd+Shift+9`) — Cursor-Aware Fullscreen + Annotate**: Full annotation suite (**Rect, Line, Arrow, Freehand Pen, Text, Mosaic Blur, Eyedropper `I`, Colors, Stroke Width, Undo `Cmd+Z`, Save `Cmd+S`, Copy `Cmd+C`**) plus offline **Vision.framework OCR (`Cmd+E` / `🔤 OCR`)** supporting Vietnamese & English.
   - **Mode 3 (`Cmd+Shift+8`) — Cursor-Aware Fullscreen + Instant Copy** & **🎨 Screen Color Picker (Eyedropper)** with magnified 7×7 pixel loupe copying HEX / RGB / HSL from the Menu Bar Popover.
3. **🖱️ External Mouse Customization, Reverse Scroll & 120Hz Smooth Scroll (`core-input`)**:
   - **120Hz ProMotion Smooth Scroll**: Interpolates discrete external mouse wheel notches into fluid pixel-level gliding without affecting MacBook Trackpad gestures.
   - **Independent Reverse Mouse Scroll**: Reverse external mouse wheel scroll direction (standard Windows direction) while keeping Natural Scrolling intact on your MacBook Trackpad.
   - **Per-App Mouse Button Profiles (Mouse 3 / 4 / 5)**: Keep default Forward/Back web page navigation in browsers (`Chrome`, `Safari`, `Arc`, `Brave`, `Edge`, `Firefox`) while automatically switching between open macOS Desktops (`Spaces`) in other applications.
3. **🧠 Zero-RAM-Leak Real-Time Hardware & Responsive Process Table**:
   - **Apple Silicon GPU Telemetry (`IOAccelerator`)**: Reads live GPU Device/Renderer/Tiler utilization %, GPU core count, Metal family, and Unified Memory (VRAM In-Use / Allocated / 75% Max ceiling), plus per-core CPU mini load bars.
   - **Zero-Memory-Leak Polling**: Uses in-place DOM row recycling (`syncProcessRowsDom` + `removeChild`), event delegation, and `retain()` PID pruning so running the monitor 24/7 never increases WebKit or Rust RAM usage.
   - **Responsive Process Table**: Automatically adapts column visibility (`< 980px`, `< 780px`, `< 580px`) so the table never breaks when tiled to half/quarter screen.
4. **👯 3-Stage Parallel Duplicate File Scanner (`rayon`) with Database Protection**:
   - Ultra-fast 3-stage pipeline (`Byte Size Grouping` -> `8KB Edge Hash` -> `Full 128-bit Content Hash`).
   - **Smart Database Protection**: Automatically locks and skips internal database engine storage files (`.ibd`, `.frm`, `.myd`, `PG_VERSION`, `.db-wal`, `WiredTiger`) while still scanning standard `.sql` dump/script files, plus customizable folder exclusions and 1-click **"⚡ Auto-Select Copies (Keep 1 Original)"**.
5. **⚡ Native Carbon Hotkeys & Seamless macOS Window Polish**:
   - Hybrid **Carbon `RegisterEventHotKey`** + `CGEventTap` engine ensures window tiling shortcuts (`Ctrl+Option+C`, arrows, etc.) work reliably even when secure inputs or other apps are active, plus direct Cocoa `NSWindow:setFrame:display:animate:` self-snapping.
   - Automatically hides the macOS Dock icon (`NSApplicationActivationPolicyAccessory`) when minimized to the Menu Bar, and renders crisp rounded transparent corners on the Menu Bar Popover.
6. **🏗️ Pure Rust + Metal GPU Architecture, Backup & Automated Tests**:
   - Built with **6 domain Rust crates** (`core-monitor`, `core-display`, `core-clipboard`, `core-window`, `core-input`, `core-cleaner`), native `egui` + `wgpu` Metal GPU rendering (~50 MB RAM), JSON **Export / Import Configuration**, mandatory **SHA-256** update verification, and a comprehensive automated Unit & Integration test suite.

---

### ✨ Version 2.4.0 — Live Region Translation, Native Edge-Snap Preview & Hardened Pure-Rust Core
See [`CHANGELOG.md`](CHANGELOG.md) for the complete changelog:
1. **🌐 Offline Live Region Translation (`Cmd+T` / `🌐 Translate`)**:
   - Powered by Apple `Translation.framework` (`macOS 26+`) with automatic language detection (`NaturalLanguage.framework`), per-line streaming (`session.translate(batch:)`), exact-string table deduplication, pass-through filtering for IDs/timestamps/names, and 2-minute idle `TranslationSession` RAM eviction (plus optional GGUF add-on fallback for older macOS).
   - In-place rendering with auto-fit sizing, 2D non-overlapping boxes, `A-`/`A+` font scaling, opt-in `¶ Merge`, `VI | EN | JA` target switching, per-session result caching, and click-to-toggle individual lines (`👁 Show all`).
2. **🧲 Multi-Monitor Edge Snap Fixes, Top/Bottom Halves & Cocoa Ghost Preview**:
   - Snaps unfocused background & multi-window apps accurately across dual monitors via `CGWindowID` tracking and `AXEnhancedUserInterface` handling, adds top/bottom half edge zones, and draws a borderless Cocoa Ghost Preview wireframe while dragging.
3. **🔐 TCC Permissions Reset, `CGEventTap` Auto-Recovery & Mandatory SHA-256 Updater**:
   - Fixed unconditional TCC Reset (`Accessibility` & `ScreenCapture`) with automatic dead `CGEventTap` recovery and enforced `SHA256SUMS.txt` verification on GitHub API update fallback.

### ✨ Version 2.5.0 — Quick Selection Action Bar, Chinese Translation, Plain-Text Paste & Scalable i18n
See [`CHANGELOG.md`](CHANGELOG.md) for the complete changelog:
1. **✨ Native Quick Selection Action Bar & Global Paste as Plain Text**:
   - Floating Cocoa `.nonactivatingPanel` toolbar above highlighted text in any app: `Copy`, `Cut`/`Paste Plain`, `Open URL`, `Send Email`, `Web Search` (Chrome-first with default fallback), `Open Maps`, `Aa` word count & case transform, instant offline currency/temperature/unit/timezone converter, and inline streaming offline Translate (`VI | EN | JA | ZH-S | ZH-T`).
   - Off-main-thread AX lookup with safe `Cmd+C` restore fallback + global **`Cmd+Shift+Option+V`** Paste as Plain Text shortcut.
2. **🇨🇳 Simplified & Traditional Chinese Translation + Copy Translated Image**:
   - Full `zh-Hans` / `zh-Hant` support across Apple Translation and ICU script transforms, WYSIWYG **`🖼️ Copy Translated Image`** PNG export, and a compact 2-row Live Translation HUD.
3. **🌐 Single-File-Per-Language i18n Architecture (`locales/*.json`) & Clean UI**:
   - Auto-discovered `locales/*.json` catalogs (`704` keys), dynamic language selectors across Rust & Swift, automatic CJK font loading, key/placeholder parity tests, and clean competitor-free UI strings.

### ✨ Version 2.5.1 — Smart Same-Language Skip for Auto-Translate on Capture
1. **🎯 Smart Same-Language Skip (`should_auto_translate_blocks`)**:
   - When "Auto-translate immediately after dragging selection" is enabled, OCR and language detection run silently and skip opening the translation overlay/HUD whenever the detected source language already matches the target language (e.g., Vietnamese → Vietnamese) or when no translatable text is present (empty/numbers/timestamps/URLs). Session OCR caching stays warm so manual **Translate** (`Cmd+T`) still opens instantly.
2. **🇻🇳 Uppercase Vietnamese Detection**:
   - Lowercased input before checking Vietnamese diacritics in both Swift (`omni_swift_detect_lang`) and Rust (`detect_text_language`) so ALL-CAPS Vietnamese headings are reliably detected as `vi`.

### ✨ Version 2.5.2 — Major Memory Footprint Optimization (~793 MB → ~21–55 MB Idle)
1. **🎨 Zero-Leak `CAMetalLayer` & Fullscreen Swapchain Reclaim**:
   - Pre-installed a retain-balanced `CAMetalLayer` before `wgpu` surface creation and swapped to a lightweight `CALayer` on hide, eliminating ~626 MB of leaked swapchain `IOSurface`s (`0 KB` idle), disabled 4x MSAA on fullscreen screenshot overlays (~128 MB peak reduction), and reused parked overlay windows cleanly.
2. **⚡ `@autoreleasepool` Draining & Zero-Copy `mmap` Fonts**:
   - Wrapped `CGEventTap` (`CFRunLoopRunInMode`), background polling threads, and smooth scroll in Objective-C autorelease pools, deduplicated Menu Bar status KVO updates, and memory-mapped system fonts (`Arial Unicode.ttf`, `PingFang`, `SFNS`) read-only (`0 KB` dirty heap).
3. **🧠 Lean SQLite Clipboard & 75s Idle `--ocr-worker` Isolation**:
   - Moved Clipboard pagination/offsets into SQLite without loading `full_text` into RAM up front, reused a TTL-cached `LanguageAvailability` instance, and isolated Vision OCR into an auto-exiting `--ocr-worker` subprocess that frees ~30.5 MB of Neural Engine caches after 75s idle.

### ✨ Version 2.5.3 — macOS 26 Offline Translation Fix (Regional Variants, Cache & Pack Status)
1. **🌍 Regional Variant Resolution & Fallback Retry (`translate_bridge.swift`, `translate.rs`)**:
   - Resolved concrete `Locale.Language` pairs directly from `LanguageAvailability().supportedLanguages` (`en-US`, `en-GB`, `en-AU`, `en-CA`, `en-SG`, `zh-Hant-TW`, `zh-Hant-HK`, etc., prioritizing `Locale.current.language`), normalized underscore codes (`en_GB`, `vi_VN`), added `TranslationSession.isReady` probing, typed `TranslationError` classification, and regional retry fallback with `stderr` diagnostics.
2. **♻️ Positive-Only Cache & Instant Invalidation (`translate_bridge.swift`, `dashboard.rs`)**:
   - Removed permanent negative availability caching and the retained `LanguageAvailability` singleton; added `clear_translation_cache()` wired into Settings `🔄` refresh and **Open Language Settings** so newly installed packs take effect immediately without restarting.
3. **📊 Accurate Installed Source Pack Status (`tab_settings.rs`)**:
   - Excluded ICU `zh-Hans ↔ zh-Hant` conversion from Apple pack counts, displayed actual installed source tags (e.g., `EN, JA, ZH-S, ZH-T, KO → VI`), and surfaced **Open Language Settings** whenever the primary source pack (`EN` or `VI`) is missing.

### ✨ Version 2.5.4 — Cross-Display Left/Right Window Snapping
1. **🖥️ Seamless Cross-Display Stepping (`core-window`, `tiling.rs`, `macos_window.rs`)**:
   - Pressing `right_half` when already snapped to the right half of a monitor jumps straight to the left half of the adjacent monitor on the right (and symmetrically for `left_half`), clamping at physical outer edges. Works across arbitrary `NSScreen.screens` ordering (negative-X left displays, 3+ monitors), ignores vertically stacked monitors, handles Terminal cell-rounding and min-width clamped apps via `LAST_SNAP_STATES`, and keeps mouse edge-snap drops strictly on the target display.
   - Applies identically to both external macOS apps and `MacOmniTool`'s own window, covered by `test_cross_display_left_right_half_stepping`.

---

## 🏗️ Modular Project Structure

```text
mac-omni-tool/
├── Cargo.toml                      # Rust Workspace configuration (v2.5.4, MIT License)
├── build.rs                        # Build-time locale JSON auto-discovery & Translation weak-link
├── locales/                        # Single-file-per-language JSON catalogs (en.json, vi.json, ...)
├── LICENSE                         # MIT Open-Source License (Copyright (c) 2026 khacthang)
├── .github/FUNDING.yml             # GitHub Sponsors & Ko-fi configuration
├── build_installer_dmg.sh          # Release bundler for MacOmniTool.app, .dmg & .zip
├── README.md                       # Project documentation (English)
├── README.vi.md                    # Project documentation (Vietnamese)
├── docs/                           # Technical documentation suite
├── src/                            # Root binary crate (Pure Rust + Metal GPU UI & Event Loop)
│   ├── main.rs                     # Bootstrap & winit EventLoop coordinator
│   ├── config_io.rs                # JSON Configuration Export / Import backup
│   ├── events.rs                   # AppUserEvent definitions & screenshot session state
│   ├── i18n.rs                     # Embedded JSON catalog lookup (t/tf), CJK check & UI preferences
│   ├── macos_window.rs             # NSWindow styling, Dock icon policy & Cocoa snapping
│   ├── menubar.rs                  # Native NSStatusBar item (❖) & Keep Awake status
│   ├── single_instance.rs          # flock single-instance lock & wakeup IPC
│   ├── updater.rs                  # Mandatory SHA-256 verified GitHub update engine
│   └── gpu_ui/                     # Metal GPU UI (egui + wgpu)
│       ├── mod.rs                  # GpuContext, surfaces, theme tokens & shared widgets
│       ├── dashboard.rs            # Main Dashboard (Displays, Hardware, Clipboard, Tiling)
│       ├── tab_mouse.rs            # External Mouse & Smooth Scroll tab
│       ├── tab_cleaner.rs          # System Cleaner, Duplicates, Uninstaller & Large Files
│       ├── tab_settings.rs         # Settings, Shortcuts, Permissions, Backup & About
│       ├── overlays.rs             # Menu Bar Popover, Clipboard Drawer & Alt-Tab overlays
│       └── screenshot.rs           # Multi-Monitor Screenshot, Vision OCR & Eyedropper
├── crates/                         # 6 Domain Workspace Library Crates
│   ├── core-monitor/               # IOHID thermal sensors, IOAccelerator GPU, CPU/RAM/Processes
│   ├── core-display/               # DisplayServices, Apple Silicon DDC/CI, Caffeine, OCR, Color Picker
│   ├── core-clipboard/             # 1,000-item SQLite WAL store, Privacy rules, Retention & Pasteboard
│   ├── core-window/                # NSScreen visibleFrame, AXUIElement Tiling, Edge Snap, Alt-Tab, TCC
│   ├── core-input/                 # Carbon RegisterEventHotKey, CGEventTap, 120Hz Smooth Scroll
│   └── core-cleaner/               # Junk scanner, NSFileManager Trash, rayon Duplicates, Uninstaller
└── tests/
    └── integration_test.rs         # Workspace-wide integration test suite
```

---

## 🛠️ Quick Start, Testing & Packaging

```bash
# 1. Run all unit & integration tests across the workspace
cargo test --workspace

# 2. Run in development mode
cargo run

# 3. Build optimized release MacOmniTool.app and MacOmniTool-Installer.dmg
./build_installer_dmg.sh
```

---

## 📚 Technical Documentation

- [System Architecture & Native macOS FFI (`docs/ARCHITECTURE.md`)](file:///Users/khacthang/Documents/project/Rust-learn/mac-omni-tool/docs/ARCHITECTURE.md)
- [Modular UI Structure, i18n & DOM Memory Management (`docs/UI_STRUCTURE.md`)](file:///Users/khacthang/Documents/project/Rust-learn/mac-omni-tool/docs/UI_STRUCTURE.md)
- [JSON-RPC API Reference (`docs/API_REFERENCE.md`)](file:///Users/khacthang/Documents/project/Rust-learn/mac-omni-tool/docs/API_REFERENCE.md)
- [Development, Testing & Packaging Guide (`docs/DEVELOPMENT_AND_TESTING.md`)](file:///Users/khacthang/Documents/project/Rust-learn/mac-omni-tool/docs/DEVELOPMENT_AND_TESTING.md)

---

## 👨‍💻 About the Author & Free Community Edition

- **Author**: **boykhacthang** ([@boykhacthang](https://github.com/boykhacthang/mac-omni-tool))
- **Repository**: [https://github.com/boykhacthang/mac-omni-tool](https://github.com/boykhacthang/mac-omni-tool) (`git@github.com:boykhacthang/mac-omni-tool.git`)
- **Edition**: **Free Community Edition** — 100% free, open-source, no ads, no telemetry, and no subscriptions.
- **Contributions**: Pull requests, bug reports, and new locale translations (`src/i18n.rs`) are warmly welcome!

---

## ☕ Support me on Ko-fi

If **Mac Omni Tool** saves you time and replaces multiple paid utilities on your Mac, consider supporting the author on **Ko-fi** so new features and macOS updates keep coming:

[![Support me on Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/I1R72A1475)

- ☕ **Ko-fi**: [https://ko-fi.com/I1R72A1475](https://ko-fi.com/I1R72A1475)
- ⭐ **Star this repository on GitHub** to help more macOS users discover the project!


---

## 📄 License

Distributed under the **MIT License** — Free Community Edition. See [`LICENSE`](file:///Users/khacthang/Documents/project/Rust-learn/mac-omni-tool/LICENSE) for full details.
Copyright © 2026 **boykhacthang**.

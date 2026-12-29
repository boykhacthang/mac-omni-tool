# 🛠️ Mac Omni Tool — Bộ Công Cụ Hệ Thống Đa Năng Cho macOS (Bản Cộng Đồng Miễn Phí)

> 🌐 **Language / Ngôn ngữ**: [🇬🇧 English](README.md) | **[🇻🇳 Tiếng Việt](README.vi.md)**

[![Edition](https://img.shields.io/badge/Phiên_bản-Free_Community-10b981?style=flat-square)](#)
[![Version](https://img.shields.io/badge/Version-2.5.4-3b82f6?style=flat-square)](#)
[![License: MIT](https://img.shields.io/badge/Giấy_phép-MIT-f59e0b?style=flat-square)](LICENSE)
[![Platform](https://img.shields.io/badge/macOS-Apple_Silicon_(arm64)-000000?style=flat-square&logo=apple)](#)
[![Built with Rust](https://img.shields.io/badge/Ngôn_ngữ-Rust-dea584?style=flat-square&logo=rust)](#)
[![Author](https://img.shields.io/badge/Tác_giả-boykhacthang-8b5cf6?style=flat-square)](https://github.com/boykhacthang/mac-omni-tool)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support_me_on_Ko--fi-72a4f2?style=flat-square&logo=ko-fi&logoColor=white)](https://ko-fi.com/I1R72A1475)

**Mac Omni Tool** là bộ công cụ hệ thống đa năng (**All-in-One — Phiên bản Cộng đồng Miễn phí & Mã nguồn mở 100%**) dành cho macOS (**Apple Silicon M1/M2/M3/M4 — arm64**), được phát triển bởi **[boykhacthang](https://github.com/boykhacthang/mac-omni-tool)**. Ứng dụng được viết bằng **Pure Rust** với giao diện **Metal GPU (`egui` + `wgpu`)**, kết hợp trực tiếp với các Native Frameworks của Apple (`IOKit`, `CoreGraphics`, `DisplayServices`, `CoreAudio`, `Vision`, `Carbon`, `ApplicationServices`, `AppKit`), giúp thay thế hơn 7 phần mềm trả phí trên Mac chỉ trong một gói `.app` duy nhất (~50 MB RAM).

---

## 📥 Tải Về Bộ Cài Đặt Sẵn (`.dmg` / `.zip` — Không Cần Build Lại)

Người dùng chỉ cần tải trực tiếp bộ cài **`.dmg`** hoặc **`.zip`** đã được đóng gói sẵn bên dưới về dùng ngay mà không cần cài Rust hay biên dịch lại mã nguồn:

| Phiên bản | Trạng thái | 💿 Bộ cài `.dmg` chuẩn macOS | 🗜️ Bản nén `.zip` gọn nhẹ | 📋 Trang Release |
| :--- | :--- | :--- | :--- | :--- |
| **v2.5.4** | 🌟 **Mới nhất (Khuyên dùng)** | [**⬇️ Tải `MacOmniTool-v2.5.4-Installer.dmg`**](https://github.com/boykhacthang/mac-omni-tool/raw/main/releases/v2.5.4/MacOmniTool-v2.5.4-Installer.dmg) | [**⬇️ Tải `MacOmniTool-v2.5.4-macOS.zip`**](https://github.com/boykhacthang/mac-omni-tool/raw/main/releases/v2.5.4/MacOmniTool-v2.5.4-macOS.zip) | [GitHub Release v2.5.4](https://github.com/boykhacthang/mac-omni-tool/releases/tag/v2.5.4) |
| **v2.5.3** | 📦 **Bản ổn định trước** | [**⬇️ Tải `MacOmniTool-v2.5.3-Installer.dmg`**](https://github.com/boykhacthang/mac-omni-tool/raw/main/releases/v2.5.3/MacOmniTool-v2.5.3-Installer.dmg) | [**⬇️ Tải `MacOmniTool-v2.5.3-macOS.zip`**](https://github.com/boykhacthang/mac-omni-tool/raw/main/releases/v2.5.3/MacOmniTool-v2.5.3-macOS.zip) | [GitHub Release v2.5.3](https://github.com/boykhacthang/mac-omni-tool/releases/tag/v2.5.3) |
| **v2.5.2** | 📦 **Bản lưu trữ** | [**⬇️ Tải `MacOmniTool-v2.5.2-Installer.dmg`**](https://github.com/boykhacthang/mac-omni-tool/raw/main/releases/v2.5.2/MacOmniTool-v2.5.2-Installer.dmg) | [**⬇️ Tải `MacOmniTool-v2.5.2-macOS.zip`**](https://github.com/boykhacthang/mac-omni-tool/raw/main/releases/v2.5.2/MacOmniTool-v2.5.2-macOS.zip) | [GitHub Release v2.5.2](https://github.com/boykhacthang/mac-omni-tool/releases/tag/v2.5.2) |

### ⚡ Hướng dẫn Cài đặt Nhanh (30 Giây)
1. Tải file **`MacOmniTool-v2.5.4-Installer.dmg`** ở bảng trên và mở lên.
2. Kéo **`MacOmniTool.app`** thả vào thư mục **`Applications`**.
3. **Mở khóa lần đầu trên máy Mac mới**: Vì đây là bản cộng đồng miễn phí không thu phí chứng chỉ Apple Developer (\$99/năm), ở lần mở đầu tiên bạn chỉ cần bấm đúp vào file **`Mo-Khoa-App-Tren-May-Moi.command`** có sẵn trong `.dmg` (hoặc chạy lệnh sau trong Terminal):
   ```bash
   xattr -cr /Applications/MacOmniTool.app && open /Applications/MacOmniTool.app
   ```

### 🔔 Thông Báo Phiên Bản Mới & Cập Nhật Chủ Động (Do Người Dùng Quyết Định)
- **Dành cho Người dùng (Chỉ thông báo — Không tự ý cập nhật ngầm)**:
  - `Mac Omni Tool` kiểm tra bản mới từ [`releases/latest.json`](https://raw.githubusercontent.com/boykhacthang/mac-omni-tool/main/releases/latest.json) khi mở app (hoặc kiểm tra thủ công tại **` -> Mac Omni Tool -> Check for Updates…`** / **`Cài đặt -> Kiểm tra cập nhật`**) và **chỉ hiển thị thanh thông báo** khi có phiên bản mới.
  - Ứng dụng **tuyệt đối không tự động cập nhật ngầm**. Người dùng hoàn toàn chủ động xem nội dung thay đổi (Release Notes) và tự chọn: **⬆️ Cập nhật lên bản mới** (có bước xác nhận rõ ràng trước khi tải `.zip`, kiểm tra mã băm **SHA-256**, cập nhật `/Applications/MacOmniTool.app` và khởi động lại), **💿 Tải file `.dmg` tự cài**, **⏰ Để sau**, hoặc **📌 Bỏ qua phiên bản này**.
- **Dành cho Nhà phát triển (Phát hành bản mới chỉ với 1 lệnh)**:
  - Khi muốn tung ra bản cập nhật mới (ví dụ `2.1.0`), chỉ cần chạy duy nhất 1 lệnh:
    ```bash
    ./publish_release.sh 2.1.0 "Mô tả các tính năng mới của bản 2.1.0"
    ```
  - Script sẽ tự động nâng version trong `Cargo.toml`, build bản Release tối ưu, đóng gói `.dmg` & `.zip` vào `releases/v2.2.0/`, tính mã SHA-256, cập nhật `releases/latest.json`, tạo Git Tag `v2.2.0` và đẩy thẳng lên GitHub để mọi máy client nhận thông báo cập nhật ngay lập tức.

---

## 🚀 Các Tính Năng Qua 2 Phiên Bản (`v1.0` & `v2.0`)

### 🌟 Phiên bản 1.0 — Nền tảng All-in-One Cốt lõi
Phiên bản 1.0 xây dựng trọn bộ công cụ điều khiển hệ thống macOS:
1. **☀️ Điều khiển Màn hình, DDC/CI, Keep Awake & Bảo vệ Mắt (`core-display`)**:
   - Điều chỉnh độ sáng phần cứng (`DisplayServices` / `CoreDisplay`) cho màn hình Apple và **DDC/CI thật (`IOAVService` I2C trên Apple Silicon)** cho màn hình rời.
   - Giảm sáng sâu bằng phần mềm (Gamma LUT 15%–100%), lọc ánh sáng xanh (Warmth), cùng nút **Keep Awake / Giữ máy thức (`15m` / `1h` / `∞`)** ngay trên Menu Bar Popover (`IOPMAssertionCreateWithName`).
   - Chuyển đổi nhanh giao diện **macOS Sáng / Tối** và **Giao diện App Sáng / Tối**.
2. **🔊 Chuyển nhanh Thiết bị Âm thanh & AirPods (`CoreAudio`)**:
   - Thanh trượt âm lượng, nút mức âm lượng nhanh (`25% / 50% / 75% / 100%`), tắt tiếng và chuyển đổi tức thì giữa **AirPods, Loa ngoài MacBook, Tai nghe Bluetooth/Có dây, USB DAC, Loa màn hình HDMI/DisplayPort**, kèm chọn Micro đầu vào.
3. **🌡️ Giám sát Phần cứng & Nhiệt độ (`core-monitor`)**:
   - Đọc trực tiếp cảm biến nhiệt độ (`IOHIDEventSystemClient`: CPU SoC, GPU, Pin/PMU), mức dùng CPU/RAM/SSD, băng thông mạng Live I/O và hiển thị thông số trực tiếp trên thanh Menu Bar (`❖ 45°C • 8.2%`) kèm Popup điều khiển nhanh.
4. **📋 Quản lý Clipboard 1,000 Mục & Quyền riêng tư (`core-clipboard`)**:
   - Lưu trữ tối đa **1,000 mục** (Văn bản & Hình ảnh PNG) trong SQLite WAL (`~/Library/Application Support/MacOmniTool/`), ghim mục quan trọng, tìm kiếm, phân trang (`15 / 25 / 50` mục/trang) và ngăn kéo trượt cạnh trái (`Cmd+Shift+V`).
   - Tự động bỏ qua trình quản lý mật khẩu (`ConcealedType`, `TransientType`, `AutoGeneratedType`), hỗ trợ danh sách **App loại trừ** theo Bundle ID, ghi nhận đúng `source_app` nguồn copy và tự động xóa lịch sử cũ (`Không tự xóa / 7 / 30 / 90 ngày`).
5. **📐 Chia Cửa sổ, Kéo mép màn hình & Alt-Tab (`core-window`)**:
   - **14 bố cục chia cửa sổ tùy chỉnh phím tắt** (Chia 1/2, Góc 1/4, Tỷ lệ 2/3 & 1/3, Căn giữa 75%, Toàn màn hình, Chuyển màn hình kế tiếp và **Khôi phục kích thước cũ / Undo**) chuẩn theo `NSScreen.visibleFrame` (tự tránh Dock & Tai thỏ).
   - **Kéo thanh tiêu đề ra mép/góc màn hình để Snap** và **Alt-Tab kiểu Windows (`Cmd+Tab`)** với ảnh Live Preview.
6. **🧹 Dọn rác, Trash chuẩn macOS & Gỡ Ứng dụng (`core-cleaner`)**:
   - Quét và dọn bộ nhớ đệm (`~/Library/Caches`, Logs, Xcode DerivedData, Cargo/npm caches), chuyển vào Thùng rác bằng **`NSFileManager.trashItemAtURL`** (hỗ trợ ổ rời `/Volumes/...` và Put Back), làm trống Thùng rác (`~/.Trash`), gỡ sạch `.app` kèm tệp phụ trong `~/Library` và tìm tệp dung lượng lớn.
7. **🖱️ Tự động hóa Chuột & Cắt/Dán Finder (`core-input`)**:
   - Nhấn đồng thời **Chuột Trái + Chuột Phải** (hoặc phím `F3`) để mở Mission Control, App Exposé, Hiện Desktop hoặc Launchpad.
   - Bật **Cắt & Dán tệp (`Cmd+X` -> `Cmd+V`)** trực tiếp trong macOS Finder.

---

### 🔥 Phiên bản 2.0 — Kiến trúc Modular, Chuột Rời & Cuộn Mượt 120Hz, Chụp màn hình Đa màn hình, Đa ngôn ngữ & Chống Rò rỉ RAM
Phiên bản 2.0 tái cấu trúc toàn diện theo chuẩn Rust chuyên nghiệp và bổ sung loạt tính năng cao cấp:
1. **🌐 Đa ngôn ngữ (`i18n` — Tiếng Việt & Tiếng Anh)**:
   - Chuyển đổi tức thì tại Sidebar, màn hình Cài đặt và Menu Bar Popover (`src/i18n.rs`).
2. **📸 Chụp màn hình 3 Chế độ, OCR Tiếng Việt & Chấm màu (Color Picker)**:
   - **Chế độ 1 (`Cmd+Shift+0`) — Chụp vùng trên đa màn hình**: Lớp phủ chọn vùng & chú thích đồng thời trên mọi màn hình.
   - **Chế độ 2 (`Cmd+Shift+9`) — Toàn màn hình + Vẽ chú thích**: Đầy đủ công cụ (**Khung vuông, Đường thẳng, Mũi tên, Bút tự do, Chèn chữ, Làm mờ Mosaic, Chấm màu `I`, Chọn màu, Độ dày nét, Hoàn tác `Cmd+Z`, Lưu `Cmd+S`, Copy `Cmd+C`**) kèm **🔤 OCR (`Cmd+E`)** trích xuất chữ offline bằng `Vision.framework`.
   - **Chế độ 3 (`Cmd+Shift+8`) — Toàn màn hình + Copy tức thì** và công cụ **🎨 Chấm mã màu màn hình (Eyedropper)** với kính lúp 7×7 copy HEX / RGB / HSL từ Menu Bar Popover.
3. **🖱️ Tùy chỉnh Chuột Rời, Cuộn Chuột Ngược & Cuộn Mượt 120Hz (`core-input`)**:
   - **Cuộn chuột mượt mà 120Hz (ProMotion Smooth Scroll)**: Nội suy từng khấc con lăn vật lý thành chuyển động lướt êm ái, tự động bỏ qua cử chỉ Trackpad MacBook.
   - **Bật/Tắt Cuộn Chuột Ngược độc lập (Reverse Mouse Scroll)**: Đảo chiều con lăn chuột rời chuẩn Windows mà vẫn giữ nguyên vuốt tự nhiên trên Trackpad.
   - **Gán nút bấm chuột theo từng App (Per-App Profiles cho Mouse 3 / 4 / 5)**: Tự động dùng mặc định Tiến/Lùi trang web khi mở trình duyệt (`Chrome`, `Safari`, `Arc`, `Brave`, `Edge`, `Firefox`), và tự động chuyển qua lại giữa các Desktop (`Spaces`) đang mở khi dùng ở các ứng dụng khác.
3. **🧠 Giám sát Phần cứng Apple Silicon GPU & Bảng Tiến trình Zero-RAM-Leak**:
   - **Thông số GPU Chuyên sâu (`IOAccelerator`)**: Đọc trực tiếp % tải GPU (Device / Renderer / Tiler), số nhân GPU, chuẩn Metal, và bộ nhớ Unified VRAM (Đang dùng / Đã cấp / Trần tối đa 75% RAM), cùng biểu đồ xung nhịp từng nhân CPU (Per-Core).
   - **Cơ chế Chống tràn RAM tuyệt đối**: Tái sử dụng dòng DOM tại chỗ (`syncProcessRowsDom` + `removeChild`), ủy quyền sự kiện (Event Delegation) và dọn dẹp tiến trình đã tắt (`retain`), giúp chạy liên tục 24/7 mà không tăng RAM.
   - **Bảng Tiến trình Tự động Co giãn (Responsive)**: Tự động ẩn/hiện cột thông minh (`< 980px`, `< 780px`, `< 580px`) để không bao giờ vỡ bảng khi thu nhỏ hoặc chia đôi cửa sổ.
4. **👯 Quét Tệp Trùng lặp Đa luồng 3 Bước (`rayon`) & Bảo vệ Database**:
   - Thuật toán 3 bước siêu tốc (`Nhóm kích thước` -> `Băm nhanh 8KB đầu/cuối` -> `Băm 100% nội dung 128-bit`).
   - **Bảo vệ Database Nội bộ**: Tự động khóa và bỏ qua các tệp lưu trữ bên trong engine SQL/NoSQL (`.ibd`, `.frm`, `.myd`, `PG_VERSION`, `.db-wal`, `WiredTiger`) trong khi vẫn quét bình thường các file `.sql` dump bên ngoài; hỗ trợ thêm thư mục loại trừ và nút **"⚡ Chọn tự động bản sao (Giữ 1 bản gốc)"**.
5. **⚡ Phím tắt Carbon Native & Trải nghiệm macOS Mượt mà**:
   - Kết hợp **Carbon `RegisterEventHotKey`** và `CGEventTap` giúp các phím tắt chia cửa sổ (`Ctrl+Option+C`, mũi tên...) luôn phản hồi tức thì, kèm cơ chế tự căn chỉnh cửa sổ qua Cocoa `NSWindow`.
   - Tự động ẩn biểu tượng trên thanh Dock khi thu gọn lên Menu Bar (`🔽 Ẩn App`), và xử lý bo góc trong suốt hoàn hảo cho Menu Bar Popover.
6. **🏗️ Kiến trúc Pure Rust + Metal GPU, Sao lưu Cấu hình & Bộ Kiểm thử**:
   - Tách thành **6 thư viện Rust độc lập** (`crates/*`), giao diện **Pure Rust + Metal GPU (`egui` + `wgpu`)**, hỗ trợ **Xuất / Nhập file cấu hình JSON**, bắt buộc kiểm tra **SHA-256** khi cập nhật và bộ kiểm thử tự động toàn Workspace.

---

### ✨ Phiên bản 2.4.0 — Dịch Vùng Trực Tiếp Offline, Ghost Preview Kéo Mép & Lõi Pure Rust
Xem chi tiết đầy đủ tại [`CHANGELOG.md`](CHANGELOG.md):
1. **🌐 Dịch Vùng Trực Tiếp Offline (`Cmd+T` / `🌐 Dịch`)**:
   - Dùng Apple `Translation.framework` (`macOS 26+`) tự nhận diện ngôn ngữ (`NaturalLanguage.framework`), streaming từng dòng (`session.translate(batch:)`), khử trùng lặp ô bảng, bỏ qua giờ/số/ID/tên riêng, và tự giải phóng RAM cache `TranslationSession` sau 2 phút không dùng (kèm tùy chọn tải add-on GGUF cho macOS cũ).
   - Hiển thị tại chỗ tự co chữ, tránh chồng lấn 2D, chỉnh cỡ `A-`/`A+`, tùy chọn `¶ Gộp câu`, chuyển nhanh `VI | EN | JA`, giữ cache theo phiên chụp hiện tại và **click trực tiếp vào từng khung dịch để tắt/bật dòng đó** (`👁 Hiện tất cả`).
2. **🧲 Sửa Kéo Mép Đa Màn Hình, Thêm Nửa Trên/Dưới & Ghost Preview Cocoa**:
   - Nhận diện đúng cửa sổ đang kéo (kể cả cửa sổ nền chưa focus) qua `CGWindowID` và `AXEnhancedUserInterface`, hỗ trợ kéo chia nửa trên/nửa dưới và vẽ khung Ghost Preview Cocoa (0 MB VRAM) trước khi thả chuột.
3. **🔐 Sửa Reset Quyền, Tự Phục Hồi `CGEventTap` & Bắt Buộc SHA-256 Khi Cập Nhật**:
   - `↺ Reset Quyền` reset thẳng TCC (`Accessibility` & `ScreenCapture`) kèm tự tạo lại `CGEventTap` nếu bị vô hiệu hóa; `updater.rs` luôn kiểm tra `SHA256SUMS.txt` kể cả ở nhánh fallback GitHub API.

### ✨ Phiên bản 2.5.0 — Thanh Tác Vụ Khi Bôi Đen, Dịch Tiếng Trung, Dán Thuần & Đa Ngôn Ngữ 1 File
Xem chi tiết đầy đủ tại [`CHANGELOG.md`](CHANGELOG.md):
1. **✨ Thanh Tác Vụ Nhanh Khi Bôi Đen & Dán Văn Bản Thuần Toàn Cục**:
   - Thanh nổi Cocoa `.nonactivatingPanel` hiện ngay phía trên đoạn chữ vừa bôi đen ở mọi app: `Copy`, `Cắt`/`Dán thuần`, `Mở liên kết`, `Gửi Email`, `Tìm kiếm web`, `Mở bản đồ`, `Aa` đếm từ & đổi kiểu chữ, đổi tiền tệ/nhiệt độ/đơn vị/múi giờ 1-click và khung Dịch nhanh streaming offline (`VI | EN | JA | ZH-S | ZH-T`).
   - Đọc vùng chọn đa luồng an toàn không giật UI, kèm phím tắt toàn cục **`Cmd+Shift+Option+V`** dán văn bản thuần (xóa sạch font, màu, định dạng HTML).
2. **🇨🇳 Hỗ Trợ Tiếng Trung Giản Thể & Phồn Thể + Copy Ảnh Đã Dịch**:
   - Bổ sung `zh-Hans` / `zh-Hant` (qua Apple Translation & ICU transform), nút **`🖼️ Copy ảnh dịch`** xuất ảnh PNG đúng với các khung dịch đang hiển thị và thanh HUD dịch 2 hàng gọn gàng.
3. **🌐 Kiến Trúc Đa Ngôn Ngữ 1 File JSON/Ngôn Ngữ (`locales/*.json`) & UI Thuần Chất**:
   - Tự động nhận diện `locales/*.json` qua `build.rs` (`704` key), đồng bộ cả Rust và Swift, tự nạp font CJK khi cần, có unit test kiểm tra khớp key/placeholder và đã gỡ tên app bên thứ ba khỏi UI.

### ✨ Phiên bản 2.5.1 — Bỏ Qua Tự Động Dịch Khi Cùng Ngôn Ngữ
1. **🎯 Tự Động Bỏ Qua Khi Trùng Ngôn Ngữ (`should_auto_translate_blocks`)**:
   - Khi bật "Tự động dịch ngay sau khi kéo chọn vùng", OCR và nhận diện ngôn ngữ chạy ngầm và im lặng bỏ qua việc mở khung/HUD dịch nếu ngôn ngữ nguồn đã trùng với ngôn ngữ đích (ví dụ Tiếng Việt → Tiếng Việt) hoặc vùng chọn không có văn bản cần dịch (trống/số/giờ/URL). Cache OCR theo phiên vẫn được giữ ấm để bấm **🌐 Dịch** (`Cmd+T`) thủ công mở ngay tức thì.
2. **🇻🇳 Nhận Diện Tiếng Việt Chữ IN HOA**:
   - Chuẩn hóa chữ thường trước khi kiểm tra dấu tiếng Việt ở cả Swift (`omni_swift_detect_lang`) và Rust (`detect_text_language`) để tiêu đề Tiếng Việt viết hoa toàn bộ vẫn được nhận diện chính xác là `vi`.

### ✨ Phiên bản 2.5.2 — Tối Ưu Sâu Bộ Nhớ RAM (~793 MB → ~21–55 MB Khi Chạy Ngầm)
1. **🎨 Sửa Triệt Để Leak `CAMetalLayer` & `IOSurface`**:
   - Khởi tạo sẵn `CAMetalLayer` cân bằng retain-count trước khi tạo `wgpu::Surface` và thay bằng `CALayer` rỗng khi ẩn cửa sổ, triệt tiêu ~626 MB `IOSurface` bị rò rỉ (`0 KB` khi chạy ngầm), tắt 4x MSAA ở lớp chụp toàn màn hình (~128 MB peak tiết kiệm thêm) và tái sử dụng các cửa sổ chụp đã park.
2. **⚡ Xả `@autoreleasepool` & Nạp Font Hệ Thống Zero-Copy Bằng `mmap`**:
   - Bọc `@autoreleasepool` cho vòng lặp `CGEventTap` (`CFRunLoopRunInMode`), luồng nền và smooth scroll, chống cập nhật KVO trùng lặp trên thanh Menu Bar, đồng thời ánh xạ chỉ-đọc các font hệ thống (`Arial Unicode.ttf`, `PingFang`, `SFNS`) qua `libc::mmap` (`0 KB` dirty heap).
3. **🧠 Phân Trang SQLite Gọn Cho Clipboard & Tiến Trình Phụ `--ocr-worker` 75s Idle**:
   - Đẩy `WHERE`/`LIMIT`/`OFFSET` xuống SQLite và không nạp `full_text` khi hiển thị danh sách Clipboard (chỉ tải theo ID khi dán), tái sử dụng `LanguageAvailability` có TTL và tách Vision OCR sang `--ocr-worker` tự thoát sau 75s rảnh để trả ~30.5 MB RAM Neural Engine về cho macOS.

### ✨ Phiên bản 2.5.3 — Sửa Lỗi Dịch Offline EN → VI Trên macOS 26 (Biến Thể Vùng, Cache & Trạng Thái Gói Ngôn Ngữ)
1. **🌍 Khớp Biến Thể Vùng & Thử Lại Tự Động (`translate_bridge.swift`, `translate.rs`)**:
   - Lấy trực tiếp `Locale.Language` cụ thể từ `LanguageAvailability().supportedLanguages` (`en-US`, `en-GB`, `en-AU`, `en-CA`, `en-SG`, `zh-Hant-TW`, `zh-Hant-HK`…, ưu tiên `Locale.current.language`), chuẩn hóa mã dấu gạch dưới (`en_GB`, `vi_VN`), thêm probe `TranslationSession.isReady`, phân loại lỗi `TranslationError` rõ ràng và thử lại biến thể vùng kèm log `stderr`.
2. **♻️ Bỏ Cache Âm Tính Vĩnh Viễn & Xóa Cache Tức Thì (`translate_bridge.swift`, `dashboard.rs`)**:
   - Loại bỏ cache âm tính vĩnh viễn và singleton `LanguageAvailability` cũ; thêm `clear_translation_cache()` gắn vào nút Làm mới `🔄` và **Mở Cài đặt Ngôn ngữ** để nhận gói ngôn ngữ mới tải ngay mà không cần khởi động lại app.
3. **📊 Hiển Thị Chính Xác Gói Nguồn Đã Cài (`tab_settings.rs`)**:
   - Không còn đếm chuyển đổi ICU `zh-Hans ↔ zh-Hant` thành gói Apple đã cài; hiển thị rõ các gói nguồn thực tế (ví dụ `EN, JA, ZH-S, ZH-T, KO → VI`) và hiện nút **Mở Cài đặt Ngôn ngữ** nếu thiếu gói nguồn chính (`EN` hoặc `VI`).

### ✨ Phiên bản 2.5.4 — Chia Cửa Sổ Trái/Phải Xuyên Màn Hình
1. **🖥️ Nhảy Qua Lại Giữa Các Màn Hình Liền Kề (`core-window`, `tiling.rs`, `macos_window.rs`)**:
   - Đang ở nửa phải của màn hình và bấm tiếp phím tắt `right_half` sẽ nhảy sang nửa trái của màn hình bên phải (tương tự với `left_half` về nửa phải màn bên trái), tự giữ nguyên tại mép ngoài cùng. Hỗ trợ mọi thứ tự `NSScreen.screens` (màn ngoài tọa độ âm, 3+ màn hình), bỏ qua màn hình chồng dọc, xử lý sai số Terminal và app min-width clamp qua `LAST_SNAP_STATES`, đồng thời giữ kéo chuột edge-snap tại đúng màn hình thả.
   - Hoạt động đồng nhất cho cả ứng dụng bên ngoài lẫn chính cửa sổ `MacOmniTool`, có unit test `test_cross_display_left_right_half_stepping`.

---

## 🏗️ Cấu trúc Thư mục Dự án

```text
mac-omni-tool/
├── Cargo.toml                      # Cấu hình Cargo Workspace (v2.5.4, MIT License)
├── build.rs                        # Tự động quét locales/*.json & weak-link Translation
├── locales/                        # Từ điển 1 file JSON/ngôn ngữ (en.json, vi.json, ...)
├── LICENSE                         # Giấy phép Mã nguồn mở MIT (Copyright (c) 2026 khacthang)
├── .github/FUNDING.yml             # Cấu hình nút Sponsor / Ko-fi trên GitHub
├── build_installer_dmg.sh          # Script đóng gói MacOmniTool.app, .dmg & .zip
├── README.md                       # Tài liệu dự án (Tiếng Anh)
├── README.vi.md                    # Tài liệu dự án (Tiếng Việt)
├── docs/                           # Bộ tài liệu kỹ thuật
├── src/                            # Binary Crate chính (Pure Rust + Metal GPU UI & Event Loop)
│   ├── main.rs                     # Khởi tạo ứng dụng & winit EventLoop
│   ├── config_io.rs                # Xuất / Nhập cấu hình JSON
│   ├── events.rs                   # AppUserEvent & trạng thái phiên chụp màn hình
│   ├── i18n.rs                     # Từ điển JSON đa ngôn ngữ (t/tf), CJK & cấu hình UI
│   ├── macos_window.rs             # Tinh chỉnh NSWindow, Dock icon & Cocoa snapping
│   ├── menubar.rs                  # NSStatusBar (❖) & trạng thái Keep Awake
│   ├── single_instance.rs          # Khóa đơn tiến trình (flock)
│   ├── updater.rs                  # Kiểm tra & cập nhật có xác thực SHA-256 bắt buộc
│   └── gpu_ui/                     # Giao diện Metal GPU (egui + wgpu)
├── crates/                         # 6 Thư viện Lõi (core-monitor, core-display, core-clipboard, core-window, core-input, core-cleaner)
└── tests/
    └── integration_test.rs         # Bộ kiểm thử tích hợp toàn hệ thống
```

---

## 🛠️ Chạy thử, Kiểm thử & Đóng gói Nhanh

```bash
# 1. Chạy toàn bộ bộ kiểm thử Unit & Integration Tests
cargo test --workspace

# 2. Chạy ứng dụng ở chế độ phát triển
cargo run

# 3. Đóng gói bản cài đặt MacOmniTool.app và file MacOmniTool-Installer.dmg
./build_installer_dmg.sh
```

---

## 👨‍💻 Về Tác Giả & Phiên Bản Cộng Đồng Miễn Phí

- **Tác giả**: **boykhacthang** ([@boykhacthang](https://github.com/boykhacthang/mac-omni-tool))
- **Mã nguồn GitHub**: [https://github.com/boykhacthang/mac-omni-tool](https://github.com/boykhacthang/mac-omni-tool) (`git@github.com:boykhacthang/mac-omni-tool.git`)
- **Phiên bản**: **Free Community Edition (Bản Cộng đồng Miễn phí)** — Mã nguồn mở 100%, không quảng cáo, không thu thập dữ liệu, hoàn toàn miễn phí cho cộng đồng người dùng Mac.
- **Đóng góp**: Mọi đóng góp tính năng mới, báo lỗi hoặc bổ sung bản dịch (`src/i18n.rs`) đều được chào đón!

---

## ☕ Ủng Hộ Tác Giả (Donate / Support)

Nếu **Mac Omni Tool** giúp công việc hàng ngày trên máy Mac của bạn tiện lợi hơn, bạn có thể ủng hộ tác giả **boykhacthang** (**Khắc Thắng**) qua **VietQR** hoặc **Ko-fi** để tiếp thêm động lực phát triển thêm nhiều tính năng mới:

### 🇻🇳 Quét mã VietQR (Ngân hàng tại Việt Nam)

<p align="left">
  <img src="assets/vietqr-donate.png" alt="VietQR Donate - DAO KHAC THANG" width="220" />
</p>

- 🏦 **Ngân hàng**: Vietcombank (`970436`)
- 👤 **Chủ tài khoản**: **DAO KHAC THANG** (`thangdk`)
- 💬 **Nội dung**: `thank for mac omni`

### 🌍 Quốc tế (Ko-fi)

[![Support me on Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/I1R72A1475)

- ☕ **Ko-fi**: [https://ko-fi.com/I1R72A1475](https://ko-fi.com/I1R72A1475)
- ⭐ **Tặng 1 Star trên GitHub** để lan tỏa dự án tới cộng đồng macOS!

---

## 📄 Giấy Phép (License)

Dự án được phát hành dưới giấy phép nguồn mở **MIT License** — Free Community Edition. Xem chi tiết tại file [`LICENSE`](file:///Users/khacthang/Documents/project/Rust-learn/mac-omni-tool/LICENSE).
Copyright © 2026 **boykhacthang**.

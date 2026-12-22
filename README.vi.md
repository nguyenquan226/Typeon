# Typeon

[English](README.md) | **Tiếng Việt**

Typeon là bộ gõ tiếng Việt mã nguồn mở viết bằng Rust, dành cho lập trình viên. Bộ gõ giúp giữ nguyên mã nguồn và lệnh terminal nhờ các quy tắc theo ứng dụng, hoàn toàn không truy cập mạng và không bao giờ ghi nhật ký phím gõ.

[![CI](https://github.com/nguyenquan226/Typeon/actions/workflows/ci.yml/badge.svg)](https://github.com/nguyenquan226/Typeon/actions/workflows/ci.yml) [![Release](https://img.shields.io/github/v/release/nguyenquan226/Typeon)](https://github.com/nguyenquan226/Typeon/releases) [![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue.svg)](#giấy-phép) [![Platform](https://img.shields.io/badge/platform-Windows%20x64-0078D6.svg)](#bắt-đầu-nhanh-windows)

## Điểm nổi bật

- **Gõ tiếng Việt** — hỗ trợ Telex và VNI với cách đặt dấu thanh kiểu cũ (`hòa`, `thúy`) và kiểu mới (`hoà`, `thuý`).
- **Kiểm tra chính tả thông minh** — kiểm tra chính tả tiếng Việt theo ba trạng thái, tự động khôi phục từ tiếng Anh (`text`, `data`, `window`, `struct`, `async`, …) và hỗ trợ từ điển ngoại lệ `exceptions.txt` (ví dụ `Đắk`, `Lắk`).
- **Sửa lại từ đã gõ** — dùng `Backspace` hoặc phím mũi tên `Left`/`Right` để sửa từ vừa hoàn tất (từ phiên bản `v1.1.0`).
- **Tiện ích cho lập trình viên** — ghi nhớ chế độ V/E theo ứng dụng (`state.toml`), loại trừ ứng dụng (`excluded = true` cho terminal và IDE), tạm bỏ qua một từ (`` Alt+` ``), tùy chọn cách xuất văn bản (`backspace`, `autocomplete_fix` cho tính năng tự động hoàn thành nội tuyến của Chrome/Edge/Excel, `shift_left`).
- **Gõ tắt** — tự điều chỉnh chữ hoa/thường (`vn` / `Vn` / `VN`), dán văn bản dài và nhiều dòng qua clipboard mà vẫn bảo toàn dữ liệu phi văn bản, đồng thời hỗ trợ tra cứu theo chuỗi phím gốc.
- **Gọn nhẹ và ổn định** — một tệp thực thi Windows khoảng 1 MB (`typeon.exe`), chạy âm thầm ở khay hệ thống với biểu tượng V/E và menu thiết lập giữ mở, tự khôi phục hook sau thời gian không hoạt động/ngủ/mở khóa, ghi TOML nguyên tử và phục hồi cấu hình lỗi (`config.toml.broken`).

## Bắt đầu nhanh (Windows)

Tải xuống từ [GitHub Releases](https://github.com/nguyenquan226/Typeon/releases).

| Tệp | Mục đích |
|---|---|
| `typeon-vX.Y.Z-x86_64-pc-windows-msvc.zip` | Gói đầy đủ được khuyến nghị |
| `typeon.exe` | Tệp thực thi độc lập |
| `SHA256SUMS.txt` | Mã kiểm tra của bản phát hành |

Kiểm tra mã SHA-256 bằng PowerShell và đối chiếu với `SHA256SUMS.txt`. Thay phiên bản trong lệnh bằng phiên bản đã tải xuống.

```powershell
Get-FileHash .\typeon-v1.1.0-x86_64-pc-windows-msvc.zip -Algorithm SHA256
```

Giải nén nếu dùng gói ZIP, sau đó chạy `typeon.exe`.

- **Chế độ thông thường** — lưu cấu hình và trạng thái tại `%APPDATA%\Typeon\`.
- **Chế độ portable** — đặt `config.toml` (ví dụ đổi tên `config.example.toml`) hoặc tệp rỗng `portable.flag` cạnh `typeon.exe` trước khi chạy.

> [!NOTE]
> Typeon chưa được ký mã bằng chứng thư EV nên Windows SmartScreen có thể hiện cảnh báo. Sau khi kiểm tra SHA-256, chọn **More info → Run anyway**, hoặc tự biên dịch từ mã nguồn.
> Hãy tắt bộ gõ tiếng Việt tích hợp của Windows và các bộ gõ dùng hook khác (UniKey/EVKey/OpenKey) khi sử dụng Typeon.

## Phím tắt & Khay hệ thống

| Phím tắt | Tác dụng |
|---|---|
| `Ctrl+Shift` (mặc định, khi nhả phím nếu không nhấn phím nào khác) hoặc `Alt+Z` (tùy chỉnh qua `toggle_hotkey`) | Chuyển chế độ tiếng Việt / tiếng Anh cho ứng dụng đang hoạt động. |
| `` Alt+` `` (chế độ tiếng Việt) | Tạm bỏ qua biến đổi tiếng Việt cho từ hiện tại, khôi phục các ký tự đã biến đổi về chuỗi phím gốc và cho phím đi qua đến ranh giới từ tiếp theo. |
| `Backspace` / `Left` / `Right` | Sửa lại từ vừa hoàn tất mà không cần gõ lại cả từ. |

Biểu tượng khay hệ thống hiển thị `V` (đỏ) hoặc `E` (xám xanh) theo chế độ hiện tại. Menu gồm:

- `Mode: Vietnamese (V) — Switch to E` / `Mode: English (E) — Switch to V` — chuyển chế độ gõ.
- `Telex` / `VNI` — chọn kiểu gõ.
- `Old tone style (hòa, thúy)` / `New tone style (hoà, thuý)` — chọn cách đặt dấu thanh.
- `Spell check & restore English` — kiểm tra chính tả và khôi phục tiếng Anh.
- `Start with Windows` — khởi động cùng Windows.
- `Reinstall hooks` — cài lại hook.
- `Exit Typeon` — thoát Typeon.

Menu vẫn mở khi thay đổi thiết lập để bạn có thể chỉnh nhiều tùy chọn trong một lần.

## Cấu hình

Các tệp được lưu tại `%APPDATA%\Typeon\` ở chế độ thông thường hoặc cạnh `typeon.exe` ở chế độ portable. Tham khảo [config.example.toml](config.example.toml).

| Tệp | Mục đích |
|---|---|
| `config.toml` | Thiết lập chung, tùy chọn gõ và quy tắc theo ứng dụng |
| `macros.toml` | Từ điển gõ tắt |
| `exceptions.txt` | Ngoại lệ kiểm tra chính tả |
| `state.toml` | Ghi nhớ chế độ V/E theo ứng dụng |

### `config.toml`

Chọn cách xuất văn bản theo ứng dụng: `backspace`, `autocomplete_fix` hoặc `shift_left`.

```toml
schema_version = 1

[general]
input_method = "telex"
tone_style = "old"
toggle_hotkey = "ctrl+shift"

[typing]
spell_check = true
restore_invalid = true

[[apps]]
process = "WindowsTerminal.exe"
excluded = true

[[apps]]
process = "code.exe"
mode = "english"
output_strategy = "backspace"

[[apps]]
process = "chrome.exe"
output_strategy = "autocomplete_fix"
```

### `macros.toml`

```toml
[macros]
vn = "Việt Nam"
address = "Line 1\nLine 2"
```

### `exceptions.txt`

Mỗi dòng một từ. Các dòng bắt đầu bằng `#` được bỏ qua.

```text
# Place names
Đắk
Lắk
```

> [!NOTE]
> Thay đổi thủ công trong `config.toml`, `macros.toml` hoặc `exceptions.txt` có hiệu lực sau khi khởi động lại Typeon. Cấu hình TOML không hợp lệ hoặc `schema_version` không được hỗ trợ sẽ được sao lưu vào `config.toml.broken` và khôi phục thiết lập mặc định.

## Quyền riêng tư & Bảo mật

- **Không truy cập mạng** — các crate có khả năng kết nối mạng (`reqwest`, `hyper`, `tokio`, `socket2`, `rustls`, v.v.) bị cấm rõ ràng trong [deny.toml](deny.toml) và được kiểm tra trong CI bằng `cargo deny check`.
- **Không ghi nhật ký phím gõ** — nội dung phím gõ không bao giờ được lưu xuống đĩa hay ghi vào nhật ký, kể cả bản debug. Bộ đệm từ hiện tại chỉ nằm trong RAM và được xóa khi đổi cửa sổ hoặc tiêu điểm.
- **Bảo vệ trường mật khẩu** — phát hiện trường mật khẩu Win32 qua `ES_PASSWORD` / `EM_GETPASSWORDCHAR`, với đường xử lý nhanh cho Edit/RichEdit và dò tìm trên luồng riêng. Khi phát hiện, Typeon khóa chế độ tiếng Anh, tắt bộ đệm và gõ tắt.
- **Giới hạn nghiêm ngặt `unsafe`** — `ime-engine`, `ime-core`, `ime-config` và `ime-app` đều khai báo `#![forbid(unsafe_code)]`. Mã unsafe chỉ nằm ở FFI Win32 trong `ime-platform-windows` (và C ABI tương lai trong `ime-ffi`), có chú thích `// SAFETY:` và dùng `catch_unwind` quanh callback.

## Kiến trúc & Phát triển

Mũi tên liền biểu thị phụ thuộc hiện tại. Mũi tên nét đứt biểu thị kiến trúc dự kiến của giai đoạn 2.

```mermaid
flowchart LR
    app["ime-app (typeon.exe)"] --> config["ime-config"]
    app --> core["ime-core"]
    app --> windows["ime-platform-windows"]
    config --> core
    config --> engine["ime-engine"]
    windows --> core
    windows --> engine
    core --> engine
    linux["platform-linux (fcitx5, planned)"] -.-> ffi["ime-ffi (C ABI, Phase 2)"]
    ffi -.-> core
```

| Đường dẫn workspace | Crate / chức năng |
|---|---|
| `crates/engine` | `ime-engine` — mô hình âm tiết, Telex/VNI, dấu thanh, kiểm tra chính tả |
| `crates/core` | `ime-core` — phiên gõ độc lập hệ điều hành, phím tắt, quy tắc ứng dụng, gõ tắt |
| `crates/config` | `ime-config` — lưu cấu hình và trạng thái nguyên tử |
| `crates/platform-windows` | `ime-platform-windows` — hook Win32, xuất văn bản, clipboard, phát hiện mật khẩu, khay hệ thống |
| `crates/app` | `ime-app` / `typeon.exe` — ứng dụng khay hệ thống Windows |
| `crates/ffi` | `ime-ffi` — C ABI (giai đoạn 2) |
| `platform-linux/` | Addon `fcitx5` dự kiến (giai đoạn 2) |

### Yêu cầu và thiết lập

Windows x64, Visual Studio Build Tools và Rust được ghim ở phiên bản `1.100.1` trong `rust-toolchain.toml` (edition `2024`, MSRV `1.100`). Bạn cũng có thể chạy script thiết lập.

```powershell
powershell -ExecutionPolicy Bypass -File scripts/setup.ps1
```

### Biên dịch và chạy

```powershell
cargo build --release -p ime-app
.\target\release\typeon.exe
```

### Kiểm tra

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

### Đóng gói bản phát hành cục bộ

```powershell
powershell -ExecutionPolicy Bypass -File scripts/package-release.ps1 -Version v1.1.0
```

Các tệp đầu ra trong `dist\<Version>\` gồm `typeon-<Version>-x86_64-pc-windows-msvc.zip`, `typeon.exe` và `SHA256SUMS.txt`.

## Hạn chế đã biết

- **Trường mật khẩu trình duyệt/Electron** — có thể không cung cấp thuộc tính Win32 `ES_PASSWORD`. Dùng `Ctrl+Shift` hoặc quy tắc theo ứng dụng.
- **Cửa sổ chạy quyền quản trị (Administrator)** — UIPI của Windows yêu cầu Typeon chạy với mức quyền tương ứng.
- **Tự động hoàn thành nội tuyến** — với thanh địa chỉ và bảng tính trong Chrome, Edge hoặc Excel, dùng `output_strategy = "autocomplete_fix"` như trong `config.example.toml`.
- **Từ tiếng Anh trùng âm tiết tiếng Việt hợp lệ** — Telex có thể biến `test` thành `tét`, `Rust` thành `Rút`, `mix` thành `mĩ`, `six` thành `sĩ` và `see` thành `sê`. Đặt `excluded = true` cho terminal hoặc nhấn `` Alt+` ``.
- **Chỉnh cấu hình thủ công** — khởi động lại Typeon sau khi chỉnh sửa. Gõ tắt tra cứu văn bản đã biến đổi trước, sau đó dùng chuỗi phím gốc nếu cần.
- **Bố cục bàn phím và bộ gõ khác** — Typeon hướng tới bố cục bàn phím US tiêu chuẩn. Tắt bộ gõ tiếng Việt tích hợp của Windows và các bộ gõ dùng hook khác.

## Gỡ cài đặt

1. Mở menu khay hệ thống, bỏ chọn **Start with Windows**, rồi chọn **Exit Typeon**. Bạn cũng có thể xóa giá trị `Typeon` trong `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` và thoát ứng dụng.
2. Xóa `typeon.exe` và `%APPDATA%\Typeon\` (hoặc các tệp cấu hình portable cạnh tệp thực thi).

## Lộ trình

- **Giai đoạn 1 (Windows)** — đã phát hành (`v1.0.0`, `v1.1.0`; xem [CHANGELOG.md](CHANGELOG.md)).
- **Giai đoạn 2 (Linux)** — dự kiến hỗ trợ `fcitx5` qua `ime-ffi`.

## Giấy phép

Bạn có thể lựa chọn một trong hai giấy phép [MIT](LICENSE-MIT) hoặc [Apache-2.0](LICENSE-APACHE).

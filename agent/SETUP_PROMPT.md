# Nhiệm vụ: thiết lập môi trường phát triển trên Windows

Đọc `AGENTS.md` và ba file trong `docs/`. Nhiệm vụ này **chỉ thiết lập môi trường và khung dự án**, chưa viết logic gõ tiếng Việt hay hook bàn phím.

## Bước 1: Kiểm tra, chưa cài gì

Kiểm tra phiên bản Windows và các công cụ: `winget`, `git`, `rustup`, `cargo`, MSVC Build Tools, Windows SDK, VS Code. Báo bảng "đã có / còn thiếu" và các lệnh định chạy, rồi **chờ tôi duyệt**.

## Bước 2: Cài phần còn thiếu

- Dùng `winget`: Git, Rustup, Visual Studio Build Tools bản stable mới nhất (workload `Microsoft.VisualStudio.Workload.VCTools` kèm thành phần khuyến nghị).
- Rust stable toolchain MSVC, kèm `rustfmt`, `clippy`.
- `cargo install cargo-deny --locked`.
- Extension VS Code `rust-analyzer` (nếu dùng VS Code song song).

Lệnh nào cần quyền admin thì báo để tôi tự chạy. Không tắt antivirus, không đổi chính sách bảo mật toàn máy.

## Bước 3: Tạo khung dự án

- Cargo workspace với `crates/core`, `crates/ffi`, `crates/platform-windows`; tạo sẵn thư mục `platform-linux/` để trống.
- Đặt tên package của `core` sao cho không trùng crate `core` của Rust, ví dụ `ime-core`.
- `rust-toolchain.toml` ghim phiên bản stable cụ thể, edition 2024.
- Lint theo `docs/03-quy-dinh-ky-thuat.md`, `deny.toml`, `.gitignore`, `README.md`.
- `scripts/setup.ps1`: chạy lại được nhiều lần, chỉ cài phần còn thiếu.
- `.github/workflows/ci.yml`: build toàn bộ trên `windows-latest`; test riêng `core` trên `ubuntu-latest`.
- `git init`, chưa commit.

## Bước 4: Xác nhận

Chạy `cargo build --workspace` và bốn lệnh kiểm tra trong `AGENTS.md`.

## Hoàn thành khi

- Các lệnh trên chạy thành công.
- Báo cáo gồm: phiên bản đã cài, file đã tạo, lỗi còn lại và việc tôi phải làm tay.

Gặp lỗi thì dừng, giải thích nguyên nhân và đề xuất cách sửa, không đi đường vòng.

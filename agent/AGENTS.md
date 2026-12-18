# Bộ gõ tiếng Việt mã nguồn mở

Viết bằng Rust. Giai đoạn 1: Windows. Giai đoạn 2: Linux (fcitx5).

## Đọc trước khi làm

- `docs/01-lo-trinh-2-giai-doan.md`: mốc và phạm vi
- `docs/02-quy-trinh-phat-trien.md`: quy trình
- `docs/03-quy-dinh-ky-thuat.md`: quy định bắt buộc

## Cách làm việc

- Trả lời bằng tiếng Việt; code, comment và commit bằng tiếng Anh.
- Trình bày kế hoạch và chờ tôi duyệt trước khi sửa code.
- Mỗi lần chỉ làm một mốc hoặc một phần nhỏ của mốc.
- Không tự thêm dependency, không đổi API của `core` khi chưa hỏi.
- Không commit, push hoặc xóa file khi chưa được đồng ý.

## Git và Codex

Chi tiết trong skill `.agents/skills/typeon-feature-workflow/SKILL.md`. Tóm tắt:

- Mỗi chức năng (slice) làm trên một nhánh riêng `<loại>/<mã-slice>-<mô-tả>`, tạo từ `master`. Không làm trực tiếp trên `master`.
- Một slice một commit (Conventional Commits, tiếng Anh). Chỉ commit sau khi tôi đồng ý; trước đó nêu danh sách file và thông điệp.
- Nhánh chính là `master`. Code và test trên nhánh con; kiểm tra xanh và được tôi đồng ý thì gộp (`--no-fast-forward`) vào `master`, rồi push. Không code trực tiếp trên `master`, không `--force`, không `--no-verify`.
- Push chỉ khi tôi yêu cầu hoặc đã đồng ý.
- Cây làm việc phải sạch trước khi bắt đầu slice mới.
- **Code và triển khai (implement):** luôn dùng Codex CLI (`codex exec`). **Điều tra (investigate) và kiểm thử (testing):** agent chính (Antigravity) thực hiện cùng với Codex, đồng thời quản lý git, review diff và chạy bộ kiểm tra cuối. Codex không được commit, push, đổi nhánh, xóa file, thêm dependency hay đổi API `core`.

## Ràng buộc

- `core` không phụ thuộc hệ điều hành và cấm `unsafe`.
- Không thêm mã hoặc crate dùng mạng. Không ghi nội dung phím vào log.
- Không chép code từ UniKey, OpenKey hay dự án GPL khác khi chưa chốt giấy phép.

## Trước khi báo hoàn thành

Chạy và báo kết quả thật:

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

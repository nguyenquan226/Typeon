# Typeon: hướng dẫn cho agent

Đọc và tuân theo [agent/AGENTS.md](agent/AGENTS.md) (quy tắc làm việc, ràng buộc, lệnh kiểm tra) và `docs/03-quy-dinh-ky-thuat.md`.

Quy trình git, nhánh, commit và cách dùng Codex: `.agents/skills/typeon-feature-workflow/SKILL.md`.

Phân công vai trò (Antigravity & Codex CLI):

- **Code và triển khai (implement):** luôn giao cho **Codex CLI** (`codex exec`) thực hiện theo quy trình trong `.agents/skills/typeon-feature-workflow/SKILL.md`.
- **Điều tra (investigate) và kiểm thử (testing):** **Antigravity thực hiện cùng với Codex** (phối hợp điều tra nguyên nhân, viết/chạy test, review diff và chạy kiểm tra).

Tóm tắt cho agent chạy không tương tác (ví dụ Codex):

- Chỉ làm đúng phạm vi được giao. Không commit, push, đổi nhánh, xóa file, thêm dependency hay đổi API công khai của `core`.
- Không `unwrap`, `expect`, `panic!` ngoài test; không `unsafe` ngoài `ffi` và `platform-windows`; không ghi nội dung phím vào log; không thêm mã dùng mạng.
- Code, comment, commit bằng tiếng Anh.
- Trước khi báo xong, chạy `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` và báo kết quả thật.

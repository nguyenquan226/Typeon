---
name: typeon-feature-workflow
description: Quy trình làm từng chức năng của dự án Typeon - tạo nhánh, giao việc code cho Codex CLI, kiểm tra, rồi commit từng chức năng. Dùng mỗi khi bắt đầu hoặc hoàn thành một lát (slice) trong kế hoạch dev, khi cần tạo nhánh, commit, hoặc dùng Codex để viết code.
---

# Quy trình một chức năng (slice) của Typeon

Đọc `agent/AGENTS.md` trước. Quy tắc ở đó luôn thắng file này. Trả lời người dùng bằng tiếng Việt; code, comment, tên nhánh và commit bằng tiếng Anh.

## Vai trò

- **Codex CLI (`codex exec`):** thực hiện toàn bộ phần viết code và triển khai (implement) theo prompt rõ ràng; phối hợp cùng Antigravity trong quá trình điều tra (investigate) và kiểm thử (testing). Không để Codex commit, push, đổi nhánh, xóa file, thêm dependency hay đổi API công khai của `core`.
- **Agent chính (Antigravity):** lập kế hoạch, quản lý git, phối hợp cùng Codex trong điều tra (investigate) và kiểm thử (testing), review diff, chạy bộ kiểm tra thật và báo cáo.

## Các bước (mỗi slice một vòng)

1. **Chọn slice.** Mỗi lần chỉ một slice trong kế hoạch (ví dụ `M1.2`). Trình bày kế hoạch ngắn và chờ người dùng duyệt trước khi sửa code.
2. **Kiểm tra cây làm việc.** `git status` phải sạch. Nếu còn thay đổi chưa commit, dừng và hỏi.
3. **Tạo nhánh** (xem mục Nhánh). Không làm trực tiếp trên `master`.
4. **Điều tra & viết test trước.** Antigravity cùng Codex điều tra vấn đề, thêm test hoặc test vector (`tests/data/*.tsv`) cho slice và xác nhận chúng thất bại đúng lý do.
5. **Giao Codex triển khai (implement)** (xem mục Codex). Mọi bước viết code và chỉnh sửa cài đặt giao cho Codex thực hiện cho tới khi test pass.
6. **Review diff** bằng `git diff`. Kiểm tra: không `unwrap`/`expect`/`panic!`, không `unsafe` ngoài `ffi` và `platform-windows`, không cắt `&str` theo byte, không log nội dung phím, không có dependency hay thay đổi API ngoài phạm vi. Sửa hoặc yêu cầu Codex sửa.
7. **Chạy kiểm tra thật** và báo kết quả nguyên văn:
   ```powershell
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo deny check
   ```
   `cargo deny check` cần mạng để tải advisory db, có thể cần chạy ngoài sandbox. Lỗi thì dừng, nêu nguyên nhân, không đi đường vòng.
8. **Đề xuất commit và chờ đồng ý.** Nêu danh sách file và thông điệp commit. Chỉ commit sau khi người dùng đồng ý.
9. **Commit.** Một slice = một commit (hoặc vài commit nhỏ cùng nhánh). Dùng `git add` theo đường dẫn cụ thể, không dùng `git add -A`. Không `--no-verify`, không `--amend`/`force` khi chưa được yêu cầu.
10. **Gộp vào `master` khi slice đã pass và được đồng ý.** Chỉ gộp khi 4 lệnh kiểm tra xanh trên nhánh con. Trình tự: `git switch master`, `git merge --no-ff <nhánh-con>` (nếu `master` đã đi tiếp thì cập nhật nhánh con trước và chạy lại kiểm tra), chạy lại kiểm tra trên `master`, rồi mới `git push origin master` và push nhánh con nếu cần. Không code trực tiếp trên `master`, không `--force`. Chỉ xóa nhánh con khi được đồng ý.

## Nhánh

- Tên: `<loại>/<mã-slice>-<mô-tả-ngắn>`, chữ thường, gạch nối. Ví dụ: `feat/m1-2-telex-basic`, `fix/m1-6-double-key-cancel`, `docs/adr-engine-split`, `chore/ci-cache`.
- Loại: `feat`, `fix`, `docs`, `chore`, `test`, `refactor`.
- Tạo từ `master` mới nhất: `git switch master`, `git pull --ff-only` (nếu có remote), `git switch -c <tên>`.
- **Tạo nhánh mới khi:** bắt đầu slice mới; sửa lỗi riêng; đổi tài liệu hoặc hạ tầng không liên quan; một thay đổi API của `core`/`ffi` (cần ADR, tách nhánh riêng).
- **Dùng tiếp nhánh hiện tại khi:** việc nằm trong cùng slice (sửa theo review, thêm test).
- Slice phụ thuộc slice trước chưa merge: tạo nhánh từ nhánh trước và ghi rõ trong mô tả PR.
- Không xóa nhánh khi chưa được đồng ý.

## Commit

Conventional Commits, tiếng Anh, thể mệnh lệnh, dòng đầu dưới 72 ký tự:

```
feat(engine): add Telex tone and circumflex rules

Implements M1.2. Adds vectors for tieengs, Vieetj, dduowcj.
```

- Loại: `feat`, `fix`, `docs`, `test`, `refactor`, `chore`, `perf`, `ci`.
- Scope là tên crate hoặc khu vực: `engine`, `core`, `ffi`, `windows`, `config`, `ci`.
- Không gộp nhiều chức năng vào một commit. Test và code của cùng slice nằm cùng commit.
- Không commit: `target/`, file chứa bí mật, log phím. `Cargo.lock` thì commit.

## Dùng Codex CLI

Đã kiểm chứng với `codex-cli 0.178.0`. Đường dẫn trên máy này (tiến trình agent không có `codex` trên PATH):

```
C:\Users\nhq36\AppData\Local\Programs\OpenAI\Codex\bin\codex.exe
```

Gọi bằng đường dẫn đầy đủ này. Chạy được khi `BypassSandbox: true`, vì sandbox của agent chặn file này. Việc đó chỉ áp dụng cho lệnh `codex`; build, test, git vẫn chạy trong sandbox. Nếu không gọi được, dừng và báo người dùng, không tự cài lại. Cờ có thể đổi theo phiên bản, đọc `codex exec --help` khi nâng cấp.

Giao việc không tương tác, chạy từ thư mục gốc repo, chỉ cho ghi trong workspace, lấy câu trả lời cuối ra file:

```powershell
& "C:\Users\nhq36\AppData\Local\Programs\OpenAI\Codex\bin\codex.exe" exec `
  -s workspace-write -C . -o .codex-last-message.txt "<prompt>"
```

- Không dùng `--dangerously-bypass-approvals-and-sandbox`, `--trust`, `--cloud`, `--worktree` nếu người dùng chưa yêu cầu.
- Prompt dài: lưu vào file rồi truyền qua stdin (`Get-Content prompt.md | codex exec ... -`).
- Review độc lập sau khi code: `codex exec review` (đọc `--help` của nó trước).
- `.codex-last-message.txt` chỉ là file tạm, không commit.

Prompt cho Codex phải gồm:

- Mục tiêu và mã slice, file cần sửa (đường dẫn cụ thể).
- Test cần làm cho pass (tên test hoặc vector).
- Ràng buộc: các luật trong `agent/AGENTS.md` và `docs/03-quy-dinh-ky-thuat.md`; **không** thêm dependency, **không** đổi API công khai của `core`, **không** commit/push/đổi nhánh/xóa file, **không** sửa ngoài phạm vi.
- Yêu cầu đầu ra: liệt kê file đã sửa và những điều chưa chắc chắn.

Sau khi Codex xong, luôn làm bước 6 và 7 ở trên. Không tin kết quả Codex tự báo. Nếu Codex tạo thay đổi ngoài phạm vi, hoàn tác phần đó (chỉ trên file do Codex tạo ra trong lần này) và nói rõ với người dùng.
Không dán bí mật, token hay nội dung phím thật vào prompt.

## Báo cáo cuối mỗi slice

Gồm: slice, nhánh, file đã thay đổi, kết quả 4 lệnh kiểm tra (nguyên văn), điều còn dở và việc người dùng cần quyết định.

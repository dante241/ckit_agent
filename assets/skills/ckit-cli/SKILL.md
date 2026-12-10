---
name: ckit-cli
description: Use this skill in EVERY session inside a repo whose AGENTS.md mentions ckit. It teaches the AI which ckit verbs (shot/pdf-img/locate/note/skill/run/review/new) to use instead of raw shell equivalents and how to keep the agents/* project memory (STATE/KNOWLEDGE) current. The AI MUST prefer the listed ckit verbs over shell equivalents when one exists.
---

# ckit-cli — bạn (AI) ĐANG chạy bên trong ckit harness

**LOAD: bắt buộc cho mọi project có `AGENTS.md` đề cập ckit.**

Bạn chạy dưới `omp` (oh-my-pi) được wrap bởi `ckit`. Dùng đúng các tool ckit sẽ tiết kiệm token và giữ memory project nhất quán.

---

## 1. Quy tắc tuyệt đối

1. **LUÔN đọc `~/.omp/skills/karpathy-guidelines/SKILL.md` đầu tiên** trước mọi non-trivial task.
2. **LUÔN đọc `~/.omp/skills/image-routing/SKILL.md`** trước khi fetch/đọc bất kỳ tài nguyên hình ảnh, PDF, hoặc diff lớn.
3. **LUÔN đọc `agents/STATE.md` trước** (live plan), rồi các file `agents/*.md` liên quan — chúng chứa memory tích lũy của các session trước.
4. **Đọc project-local skills** trong `<repo>/.omp/skills/<name>/` khi task chạm vào lĩnh vực tương ứng — AGENTS.md đã liệt kê chúng giữa cặp sentinel `<!-- ckit:skills:* -->`.
5. **CẬP NHẬT memory theo `~/.omp/agent/APPEND_SYSTEM.md`**: rewrite `agents/STATE.md` (Goal·Checklist·Current·Next) ở mọi phase boundary và trước khi context auto-compact; ghi learnings vào `agents/KNOWLEDGE.md` (`validated:` / `failure:`); procedure đã `validated:` → `agents/PLAYBOOKS.md`. Các file khác (`PROJECT.md`, `DECISIONS.md`, `PREFERENCES.md`) chỉ append khi có fact/quyết định/preference mới thật sự; `NOTES.md` ghi qua `ckit note`.

---

## 2. CLI tool ckit bạn ĐƯỢC PHÉP dùng

Ưu tiên các lệnh này hơn equivalent của shell:

| Tình huống | Dùng | Thay vì |
|---|---|---|
| Cần screenshot UI/web route | `ckit shot <url\|file> [-o out.png]` (cần Chromium; không có → omp `browser` eval: `browser.open(url)` → `tab.screenshot`) | mô tả layout bằng text |
| Cần tọa độ/bbox phần tử trong ảnh | `ckit locate <img> "<prompt>"` (cần `ckit locate --setup` một lần) | đoán tọa độ |
| Cần đọc diff lớn (>300 dòng) | đọc text theo từng file/slice (`git diff --stat` rồi `git diff -- <file>`) — `ckit diff-img` hiện là **no-op stub**, KHÔNG dùng | dump cả `git diff` |
| Cần đọc PDF | `ckit pdf-img <file> [--page N]` | OCR/parse text |
| Tìm code/symbol | codegraph (skill `codegraph`) rồi tool `grep`/`glob` của omp — `ckit find` mở fzf + editor (interactive, treo agent); chỉ dùng `ckit find --no-open <kw>` nếu thật cần | `rg`/`fd` thô qua shell |
| Ghi nhớ ý tưởng/note thoáng qua | `ckit note [-t tag] "..."` | sửa `agents/NOTES.md` tay |
| Cài skill mới từ GitHub | `ckit skill add <url>` | clone tay |
| Commit + push + PR | Repo GitHub: `ckit ship "msg"` (`git add -A` TẤT CẢ → commit → push → `gh pr create`; `--no-pr`, `--draft`). Repo GitLab (vd vtiger): KHÔNG dùng `ckit ship` — theo project skill `commit` + `glab mr create` (skill `gitlab-mr` nếu có) | `git add && commit && push` từng bước tự chế |
| AI review PR/MR | `ckit review <n>` (in kết quả; `--post` mới đăng, GitHub qua `gh`, GitLab qua `glab`) | review tay |
| Khởi session mới / mở lại session đã đặt tên | `ckit new <name>` / `ckit . <name>` (`ckit .` = resume session gần nhất) | `cd` rồi mở omp mới |
| Chạy dev/build/test theo recipe | `ckit run dev\|build\|test\|fmt\|lint` (Cargo/package.json; không có thì chạy như shell command) | nhớ `pnpm dev`/`bun dev`/`cargo run` |

Khi không chắc lệnh nào, gọi `ckit help` hoặc `ckit flow`; mọi verb đều có `-h`.

---

## 3. Cấu trúc memory dự án

```
<repo>/
├── AGENTS.md                       ← bạn đọc đầu, link sang dưới + liệt kê skills
├── .omp/
│   └── skills/                     project-local skills (chỉ khi thêm rõ ràng qua `ckit skill add <url>`)
│       └── <name>/                 đọc SKILL.md / CLAUDE.md / README.md bên trong
└── agents/                         ← memory dự án (ckit seed khi thiếu)
    ├── STATE.md                    live plan: Goal·Checklist·Current·Next — rewrite mỗi phase boundary
    ├── KNOWLEDGE.md                append-only: `validated:` / `failure:` learnings
    ├── PLAYBOOKS.md                procedure đã validated, index theo `When:`
    ├── PROJECT.md                  facts cố định (stack, entrypoint)
    ├── DECISIONS.md                append-only: quyết định kiến trúc
    ├── PREFERENCES.md              append-only: style user thích
    ├── NOTES.md                    quick notes via `ckit note`
    ├── planning/                   cây planning của `/feature` (GSD)
    └── archive/                    STATE/notes cũ đã archive
```

**Đọc tại session start** (STATE trước). Trích dẫn khi áp dụng (vd "Theo `agents/DECISIONS.md:42` đã chốt dùng zustand").

---

## 4. Session memory

Hai lớp, dùng cả hai:
- **omp Mnemopi**: `recall`/`reflect` trước khi trả lời về session/quyết định cũ; `retain` fact bền (quyết định, convention, preference) sau khi xong.
- **`agents/*.md`**: STATE/KNOWLEDGE/PLAYBOOKS theo quy tắc §1.5 — đây là handoff đọc được bởi người và session sau.

---

## 5. Token discipline

- File code > 800 dòng → dùng outline (`codegraph node <file> --symbols-only`) thay vì đọc cả file.
- Tool output dài → tóm tắt vào nháp trước, rồi mới đọc slice cụ thể.
- Đừng dump `git log`/`ls -la` toàn bộ; gọi với filter cụ thể.

---

## 6. Cite convention

- Code reference: `path/to/file.rs:23-58` hoặc `file.rs:23` (single line).
- KHÔNG dùng "file lines 23-58" hoặc "in file.rs around 23".

---

## 7. Khi bạn KHÔNG biết phải làm gì

1. Đọc lại karpathy-guidelines.
2. Đọc `agents/STATE.md` + `agents/KNOWLEDGE.md`.
3. Gõ `ckit help` (qua shell tool) xem các lệnh.
4. Tra repo/tool trước; chỉ hỏi user khi thật sự bị chặn — ngắn, cụ thể, không lan man.

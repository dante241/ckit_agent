# Mx-NN-PLAN — <phase name>

> Batch task của phase Mx. Mỗi task truy được về ≥1 AC + ≥1 UC (từ Mx-CONTEXT.md).
> **Thực thi:** `/feature go` chạy song song mọi task đã đủ `[depends:]` (không chờ theo đợt); task dev xong → chạy `[verify:]` ngay; lỗi → dev lại. `[verify:]` = lint/test THẬT, scoped vào task.

## Tasks

> Độ rộng đồ thị: `tầng: <n·n·n>` (số task chạy được cùng lúc ở mỗi tầng — `plan.md` §Luật phụ thuộc).

- [ ] T1: <việc>   [file: path, tests/XTest.php]   [depends: —]    [verify: <lệnh test>]   [red: tests/XTest.php]   [skill: <name>]   [tier: must-test]   [UC: UC-01]   [AC: AC-01,AC-03]
  - Hợp đồng: <chữ ký hàm/type công khai · mã lỗi test sẽ so · bố cục file/route/cờ CLI>
- [ ] T2: <việc>   [file: path]   [depends: —]    [verify: <lệnh>]   [skill: <name>]   [tier: verify-sql]    [UC: UC-02]   [AC: AC-05]
- [ ] T3: <việc>   [file: path]   [depends: T1]   [verify: <lệnh>]   [skill: <name>]   [tier: verify-only]   [UC: UC-01]   [AC: AC-08]
- [ ] T4: <việc không code: doc/config tĩnh>   [file: path]   [depends: —]   [trivial]   [skill: —]   [tier: verify-only]   [UC: UC-01]
- [ ] T0: viết bộ test nghiệm thu — mỗi mệnh đề `AC-NN.x` (trừ `[manual]`) ≥1 test tên theo mã, black-box, từ CONTEXT + `Hợp đồng:`   [file: tests/acceptance/]   [depends: —]   [trivial]   [acceptance]   [skill: <test skill>]   [UC: UC-01,UC-02]
- [ ] TZ: chạy bộ nghiệm thu   [file: —]   [depends: T0,T1,T2,T3]   [verify: python3 ~/.omp/skills/feature/scripts/gate_run.py agents/planning/<slug>/phases/<M>/M<x>-GATE.steps]   [acceptance]   [skill: —]   [tier: must-test]   [UC: UC-01,UC-02]   [AC: AC-01,AC-03,AC-05]

## Checkpoints / Gates

- **Review dimensions:** [từ config.workflow.review_dimensions, vd security, correctness, convention]
- **Verify (engine gate):** mỗi task chạy `[verify:]` qua `engine_verify`; `engine_advance` từ chối task chưa pass. Task có worktree: `engine_advance` tự chạy `[verify:]` một lần trên cây đã merge. Task `[red:]`: `engine_red` cho reviewer độc lập soát test theo AC của task, rồi phải thấy test ĐỎ trước khi file code đổi, nếu không `engine_verify` từ chối. Hết task → chạy test đầy đủ 1 lần.
- **Acceptance:** phase done ⇔ mọi AC trong Mx-CONTEXT PASS (verify ở `/feature ship` → Mx-VERIFICATION.md). KHÔNG dùng DoD mơ hồ — dùng AC.

## Kiểm tra phủ (trước khi trình gate 2)

- [ ] Mọi UC trong Requirement scope có ≥1 AC.
- [ ] Mọi AC-NN xuất hiện ở cột `[AC:]` của ≥1 task.
- [ ] Mọi task có `[UC:]` + `[AC:]` + `[skill:]` (task code `[skill: —]` = cờ đỏ) + `[verify:]` scoped (hoặc `[trivial]` nếu không code); task must-test có `[red:]`.
- [ ] `python3 ~/.omp/skills/feature/scripts/phase_gate.py agents/planning/<slug> --phase Mx --check plan` exit 0.
- [ ] `[depends:]` chỉ có cạnh thật (cần symbol/bảng/file của task kia); 2 task cùng file/tài nguyên dùng chung có phụ thuộc nhau; không vòng.

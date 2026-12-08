---
name: review-pr
disable-model-invocation: true
description: "Review GitLab Merge Request for bugs, security, logic, and AGENTS.md/pack rules compliance. Sizes the MR first (tier S/M/L/XL) to pick main-only or multi-agent review. Posts comment and auto-merges if clean."
allowed-tools: Bash(glab mr *), Bash(glab api *), Bash(git diff*), Bash(git log*), Bash(git fetch*), Bash(git show*), Bash(git merge-base*), Bash(php -l *), Bash(bash ~/.omp/shared/vtiger/pack/skills/review-pr/scripts/*), mcp__pms_*, Agent, Read, Grep, Glob
---

# Review PR (GitLab)

Review MR vào `master`: bug, bảo mật, hiệu năng, nghiệp vụ, rule code. Post comment tiếng Việt có dấu; tự merge khi sạch.

GitLab qua `glab` (không có GitLab MCP); PMS qua `mcp__pms_*`. Scripts: `S="$HOME/.omp/shared/vtiger/pack/skills/review-pr/scripts"`, chạy từ gốc repo vtiger.

## Usage

```
/review-pr 218               -> review, post, merge nếu sạch
/review-pr 218 --no-merge    -> post + label, không merge
/review-pr 218 --dry-run     -> chỉ in kết quả, không post/label/merge
/review-pr 218 --tier L      -> ép tier (S|M|L|XL), bỏ qua phân loại tự động
/review-pr <URL>             -> lấy MR number + repo từ URL
```

## Workflow

### Step 0: Input & pre-check

1. `REPO` từ URL hoặc `git remote get-url origin` (`group/project`); không có MR number → dừng: "MR number required. Usage: `/review-pr 218`".
2. `glab api "projects/<REPO url-encoded>/merge_requests/<N>"` → `state`, `draft`/`work_in_progress`, `target_branch`, `title`, `description`, `author`, `sha` (`glab mr view` không in draft/target). DỪNG nếu MR `closed`/`merged`, draft, hoặc `target_branch ≠ master` (báo: "MR !N target '<t>' is not master — /review-pr chỉ xử lý MR vào master. Dừng.").
3. Step 0.5 + 0.6 theo [references/pms-verification.md](references/pms-verification.md): review cũ (`$PREVIOUS_ISSUES`), title phải có `#<digits>`, ticket phải tồn tại trên PMS (`$TICKET_RECORD_ID`, title, description, status). Thiếu → comment BLOCKED + label `Cần Fix`, dừng.
4. Đã có review trước và author chỉ push commit sửa → dùng skill `gitlab-mr-delta-rereview` (nhanh hơn, chỉ review phần mới), không chạy lại toàn bộ.

### Step 1: Thu dữ liệu (một lời gọi `bash`, ~30 giây)

```bash
S="$HOME/.omp/shared/vtiger/pack/skills/review-pr/scripts"; D=/tmp/rpr-<N>; mkdir -p $D
glab mr diff <N> --repo $REPO > $D/diff.patch
bash $S/ep-hits.sh < $D/diff.patch > $D/ep.txt
# chạy lần lượt: cả 3 script cùng git fetch một ref, chạy song song sẽ tranh lock ref
bash $S/mr-profile.sh <N> master > $D/profile.txt 2>&1
bash $S/release-pick-preview.sh <N> master > $D/pick.txt 2>&1
bash $S/php-gate.sh <N> master > $D/gate.txt 2>&1; echo "gate exit $?"
tail -1 $D/ep.txt; tail -1 $D/pick.txt; cat $D/gate.txt $D/profile.txt
```

- Diff rỗng → post "No changes to review", dừng.
- **Gate** (`php-gate.sh`): worktree tạm = `origin/master` + merge MR, `php -l` 8.3 + PHPStan 2.2.17 trên file `.php/.inc/.service` của MR. Dòng cuối `GATE: PASS|FAIL|SKIP`. Exit 2 (thiếu `tools/vendor`, `utils.php8.php`, php@8.3) → DỪNG, báo user sửa môi trường; không bao giờ post PASS khi gate chưa chạy. Conflict với master → `GATE: FAIL`, yêu cầu rebase, review dừng ở đây.
  - Lỗi gate = finding chắc chắn, không qua validate. `method.notFound`, `variable.undefined`, `arguments.count`, `class.notFound`, `argument.type`, `return.type`, `offsetAccess.notFound`, `foreach.nonIterable`, `*.nonObject`, lint → HIGH; `missingType.*`, `phpDoc.*` → MEDIUM. Sửa theo `rule://phpstan`: CẤM `@phpstan-ignore`, ép kiểu để im lỗi, thêm baseline.
  - MR đổi chữ ký hàm → chạy thêm PHPStan trên file gọi (`codegraph callers` / `lsp references`).
  - File "Outside PHPStan gate" (vtlib, libraries, Webforms…) → review tay kỹ hơn, ghi rõ trong comment.
- **Pick** (`release-pick-preview.sh`, chỉ đọc): `PICK: CLEAN|NOISE-ONLY|CONFLICT (n)|SKIP`. Chỉ báo trước cho author, KHÔNG phải finding, KHÔNG chặn merge (gợi ý `Phụ thuộc: #...` theo `docs/release-process.md` §5).
- **EP hits** (`ep-hits.sh`): entry `rule://error-patterns` có Trigger khớp diff → `$EP_HITS` (kể cả `EP_HITS: 0`). Orchestrator tự đối chiếu thêm Trigger ngữ nghĩa (chữ ngoài backtick) và nối vào. Reviewer đã có `$EP_HITS` thì không đọc lại catalog.

### Step 2: Phân loại độ phức tạp (BẮT BUỘC trước khi review)

`mr-profile.sh` đếm dòng code (bỏ `languages/`, docs, `.md`, baseline, file build ionCube `*.php[78].php`, ảnh/font), số file, số module và các nhóm rủi ro trên dòng thêm: `schema` (migration, BlocksAndFieldsRegister), `events` (handler, cron, queue), `authz`, `file` (upload/unlink/ghi file), `money` (module inventory) — nhóm **rủi ro cao**; `sql`, `input`, `entry` (action/webhook/API), `external`, `xss`, `domain`.

| Tier | Điều kiện (script) | Cách review |
|---|---|---|
| **S** | ≤ 30 dòng code và ≤ 2 file (bất kể rủi ro); hoặc ≤ 60 dòng, ≤ 4 file, không rủi ro cao, ≤ 1 nhóm rủi ro | Main tự review hết, không spawn agent |
| **M** | còn lại | Main làm Rule + Yêu cầu ticket; 2 subagent: **Risk**, **Logic** |
| **L** | > 400 dòng code, > 15 file, ≥ 3 module, hoặc ≥ 2 nhóm rủi ro cao | Main làm Yêu cầu ticket; 3 subagent: **Risk**, **Logic**, **Rules** |
| **XL** | > 1500 dòng code | Như L, nhưng chia file theo nhóm module, mỗi nhóm 1 cặp Risk + Logic (tối đa 6 agent) + 1 Rules chung; thêm 1 MEDIUM gợi ý tách MR |

Script chỉ đo bề mặt; main đọc diff rồi **chốt tier**, ghi `Tier: X — <lý do>` vào comment:
- **Nâng** 1 bậc khi: sửa class dùng chung (`modules/Vtiger/`, `include/utils/`, `data/CRMEntity.php`, `includes/`) hoặc đổi chữ ký hàm có nhiều caller (`codegraph callers`); logic quyền, tiền, trạng thái nằm ở file không khớp pattern; ticket mô tả luồng nghiệp vụ nhiều bước; `$PREVIOUS_ISSUES` còn CRITICAL/HIGH mở.
- **Hạ** khi script đếm nhầm: nhóm rủi ro báo nhầm rõ ràng (vd `SELECT` trong chuỗi label, `.html(`/`v-html` chỉ in số hoặc chuỗi hằng), hoặc phần lớn dòng là file mã hoá/sinh tự động (ionCube, bundle build). Ghi lý do.
- Đang review tier S mà gặp rủi ro script không bắt được → nâng lên M và spawn agent cho phần đó.
- `--tier` của user thắng mọi phân loại.

### Step 3: Ngữ cảnh

1. **Rules → `$RULES_CONTEXT`**: map file đổi → rule theo bảng *Path-scoped sibling rules* trong `rule://cloudgo-development-rules`, luôn kèm rule đó; `read rule://<name>` bản đang deploy (không dùng trí nhớ/review cũ). Rule code là tiêu chí review: `scope: tool:edit/write` chỉ quyết định lúc rule tự nạp, KHÔNG phải lý do bác finding. Lọc `$EP_HITS`: bỏ entry chỉ khớp do đường dẫn hay chữ trong nhãn/chuỗi mà dòng code không mắc lỗi entry mô tả; ghi entry đã bỏ vào mục "Phạm vi đã review".
2. **Knowledge**: MR đổi hành vi nghiệp vụ (status, handler, luồng nhiều module) → `docs/knowledge/INDEX.md` §1 → `docs/knowledge/modules/<Module>.md` (§2 `flows/` khi nhiều module). Tier S thuần UI/CSS/label → bỏ qua.
3. **Yêu cầu ticket** (luôn do main làm và chốt status, không giao subagent): tách description PMS thành `REQ-01..n`, mỗi gạch đầu dòng/câu tính năng = 1 REQ, giữ nguyên tiếng Việt; bỏ dòng ghi chú (danh sách file, "đã test local", link). Thay đổi MR làm thêm ngoài ticket → ghi 1 dòng trong "Phạm vi đã review", không phải finding trừ khi có lỗi. Mô tả MR mục đích nghiệp vụ trong 1–2 câu; liệt kê business rule chính dạng "Khi X → hệ thống làm Y".
4. **Tier M/L/XL**: ghi `$D/context.md` gồm MR title/description, ticket, REQ, business rule, `$RULES_CONTEXT`, `$EP_HITS`, `$PREVIOUS_ISSUES`, gate output, đường dẫn diff và knowledge. Subagent đọc file này, KHÔNG dán diff vào prompt.

### Step 4: Review theo tier

Checklist từng trục + format trả về của subagent: [references/agents.md](references/agents.md). Subagent dùng `agent: code-reviewer`, spawn trong **một** lời gọi `task`; trong lúc chờ, main làm phần của mình (Rule / Yêu cầu ticket) và đọc `references/comment-templates.md`.

- **Chỉ review dòng thêm/sửa** (`+`). Code cũ chỉ flag khi CRITICAL (crash, lỗ bảo mật, mất dữ liệu).
- Main chốt status từng REQ (subagent chỉ báo lỗi):
  - `done` — có code đủ trong diff, **hoặc** đã có trên `master` từ MR trước của cùng ticket (evidence ghi `master:file:line` + MR/commit).
  - `partial` / `missing` — thiếu nhánh / không có ở cả diff lẫn `master` → HIGH, chặn merge (trừ khi author xác nhận tách MR).
  - `changed` — MR cố ý đổi yêu cầu và mô tả MR nêu lý do (phản hồi người dùng, quyết định mới) → MEDIUM "cập nhật mô tả ticket", không chặn.
  - `not_verifiable` — thuần giao diện, không kiểm được qua code.
- Lỗi trùng giữa các trục → gộp thành 1, giữ severity cao nhất.

### Step 5: Validate

- Chỉ validate lỗi **chặn merge** (CRITICAL / HIGH / PERFORMANCE) từ subagent. Tier M/L/XL: gom tất cả vào **một** subagent validator (`code-reviewer`, nhận `$D/context.md` + danh sách finding); mỗi finding trả `confirmed | rejected` + confidence + evidence. Tier S: main tự đọc lại đúng dòng code để xác nhận.
- MEDIUM/LOW: main tự kiểm (mở dòng code, đối chiếu rule) — không spawn.
- Lỗi gate không validate. Vi phạm rule code là lỗi thật.
- Confidence 0–100; **bỏ finding < 80**. Không hạ severity theo cảm tính, nhất là finding bảo mật ("nguồn tin cậy nội bộ" không phải lý do hạ).

### Step 6: Quyết định

| Tình huống | Hành động |
|---|---|
| `--dry-run` (thắng mọi dòng khác, kể cả comment BLOCKED ở Step 0) | Chỉ in tóm tắt + bản nháp comment; không `ask`, không post/label/merge/PMS. Xoá `/tmp/rpr-<N>`. |
| Không CRITICAL/HIGH/PERFORMANCE, không REQ `missing`/`partial`, `GATE: PASS/SKIP` | Tự post (Step 7) + label `Dev done` + merge + PMS. Không hỏi. `--no-merge`: post + label, không merge. |
| Có lỗi chặn, `GATE: FAIL`, hoặc gate chưa chạy | In tóm tắt (số lỗi theo severity, file:dòng) rồi `ask`: "Đồng ý post comment" / "Chỉnh sửa trước khi post" / "Không post, chỉ xem". KHÔNG merge. |

### Step 7: Post, label, merge, PMS

- Comment: [references/comment-templates.md](references/comment-templates.md) — tiếng Việt có dấu, lỗi chặn lên đầu.
- Label, merge, PMS: [references/merge-and-labels.md](references/merge-and-labels.md). Merge commit thường: PUT MR `squash=false remove_source_branch=false` TRƯỚC rồi mới PUT `/merge` — CẤM squash, CẤM xoá source branch, KHÔNG `glab mr merge` trần. Sau merge: PMS ticket → `Testing` bằng `$TICKET_RECORD_ID`.
- Xoá `/tmp/rpr-<N>` khi xong.

## Severity

| Level | Nghĩa | Chặn merge |
|---|---|---|
| **CRITICAL** | Crash, lỗ bảo mật, mất/hỏng dữ liệu; mâu thuẫn với rule nghiệp vụ trong `docs/knowledge` gây sai dữ liệu | Có |
| **HIGH** | Sai kết quả, lỗi logic, thiếu validate/quyền; REQ `missing`/`partial` (trừ khi author xác nhận tách MR) | Có |
| **PERFORMANCE** | Query/API trong vòng lặp (N+1); query không giới hạn trên bảng lớn ở đường chạy mỗi request; thao tác nặng mỗi request không có guard | Có |
| **MEDIUM** | Vi phạm rule/convention, thiếu ép kiểu, perf nhỏ (`SELECT *`, nghi thiếu index chưa có EXPLAIN) | Không |
| **LOW** | Style, đặt tên, gợi ý | Không |

Edge case chỉ là lỗi khi chỉ ra được input cụ thể, có thể xảy ra, gây sai kết quả/crash — khi đó xếp theo hậu quả; không có thì không flag. `GATE: FAIL` chặn merge kể cả khi lỗi gate chỉ MEDIUM.

## Không flag

- Lỗi có sẵn, không do MR tạo (trừ CRITICAL).
- Lỗi phụ thuộc trạng thái runtime giả định; lỗi chỉ linter bắt (whitespace, dấu chấm phẩy); nitpick không ảnh hưởng chất lượng.
- Code giống pattern đã có trong codebase (vd `require` cho file privilege).
- `checkPermission() { return true; }` trên View trả fragment AJAX (chỉ flag trên Action).
- `die()` trong webhook; inline `style="display:none"` để ẩn/hiện; thiếu cast trên `$current_user->id`.
- Độ dài method. File > 200 dòng chỉ flag (LOW) khi là file MỚI.

## Bất biến

- Chỉ MR vào `master`; title có `#<ticket>`; ticket tồn tại trên PMS — thiếu là chặn, không ngoại lệ.
- Diff lấy từ `glab mr diff`; gate phân tích merge-result, chạy lại nếu head đổi trước khi merge.
- Phân loại tier trước khi review; tier ghi trong comment.
- Comment luôn có "Gate tự động" và dòng tổng kết yêu cầu ticket; luôn post (trừ `--dry-run`).
- Severity theo bảng, không hạ theo cảm tính; ngưỡng confidence 80.

# Trục review và hợp đồng subagent

Tier S: main tự chạy cả 3 trục bên dưới. Tier M: subagent **Risk** + **Logic**, main làm **Rules**. Tier L/XL: 3 subagent. Mỗi trục chỉ làm phần của mình — không lặp trục khác. **Yêu cầu ticket** luôn do main làm (mục cuối).

## Prompt subagent (mỗi item trong một lời gọi `task`)

- `agent: code-reviewer`; task nêu: trục, file `$D/context.md` (đọc trước), file diff, danh sách file thuộc agent (XL: nhóm module của nó).
- Read-only: không sửa file, không checkout, không chạy PHPStan (gate đã chạy). Cần ngữ cảnh ngoài diff → `git show refs/remotes/mr/<N>:<path>` (bản của MR) hoặc `codegraph node|callers` trên repo.
- Chỉ flag dòng thêm/sửa; code cũ chỉ khi CRITICAL. Áp mục "Không flag" và bảng Severity của `SKILL.md`.
- Trả về YAML, không văn xuôi:

```yaml
findings:
  - severity: CRITICAL|HIGH|PERFORMANCE|MEDIUM|LOW
    title: "<tiếng Việt, ngắn>"
    file: "path:line"
    evidence: "<dòng code / luồng gọi chứng minh>"
    impact: "<hậu quả cụ thể, input nào gây ra>"
    fix: "<cách sửa>"
    rule: "<rule://name mục X | EP-NNN | ->"
    confidence: 0-100
```

## Risk — hiệu năng + bảo mật

Hiệu năng (`rule://performance-rules`):
- Query/API/`getInstanceById` trong vòng lặp → batch `IN (...)`.
- Query không LIMIT/phân trang trên bảng lớn; query trùng có thể gộp/cache.
- Thao tác nặng (đọc file lớn, gọi API) không có guard feature flag/config trước đó.
- `SELECT *`, nghi thiếu index (chưa EXPLAIN) → MEDIUM, không phải PERFORMANCE.

Bảo mật (`rule://security-rules`):
- SQL: mọi query `pquery()` + `?`, không nối chuỗi; LIMIT/OFFSET từ request phải `(int)`.
- Action ghi dữ liệu: `$request->validateWriteAccess()` (CSRF), `checkPermission()` thật trên Action.
- Ép kiểu khi gán mọi `$request->get()` / dữ liệu ngoài.
- XSS: JS `.text()` không `.html()`/`v-html` với dữ liệu động; `vtlib_purify()` input người dùng; TPL escape biến.
- Upload / đường dẫn file: path traversal, kiểm MIME/đuôi, file tạm được xoá.
- IDOR / mass assignment: record id từ request phải qua kiểm quyền record; không `set()` hàng loạt từ request.
- Gọi ngoài: timeout, xử lý lỗi, không log token/secret.

## Logic — nghiệp vụ + bug

Nghiệp vụ (đối chiếu knowledge trong `context.md`):
- Chuyển trạng thái đúng luồng; mâu thuẫn rule trong `docs/knowledge` → CRITICAL nếu sai dữ liệu.
- Save/update record → handler nào chạy theo (`HandlersRegister.php`)? Lặp event / ghi trùng → CRITICAL.
- Quan hệ: thêm/xoá/sửa có làm lệch record liên quan?
- Validate dữ liệu trước khi lưu; race condition khi 2 request đồng thời.

Bug: code không chạy được, logic sai với mọi input, biến chưa định nghĩa, sai chữ ký, thiếu return, off-by-one, null chưa kiểm trước khi dùng (`rule://php83` P).

## Rules — tuân thủ `$RULES_CONTEXT`

Đọc từng rule trong `$RULES_CONTEXT`; mỗi vi phạm cite tên rule + mục (php83 cite mã C/F/P/V/E). Điểm hay sót:
- Tách file: không CSS/JS inline trong PHP/TPL, không HTML trong PHP. Vị trí: CSS `modules/<M>/resources/<View>.css`; JS core view `layouts/v7/modules/<M>/resources/`, custom view `modules/<M>/resources/`; TPL core `layouts/v7/modules/<M>/`, custom `modules/<M>/tpls/`.
- Tầng: action/view/handler không chứa SQL hay rule nghiệp vụ; SQL chỉ ở Data helper / Repository.
- Header file mới (`@author`, `@email`, `@create date`); attribution comment khi sửa code người khác; comment tiếng Anh ≤ 2 dòng, không số ticket.
- Brace K&R, `else`/`catch` xuống dòng riêng; không căn thẳng `=>`.
- Autoload: không `require_once` class `<Module>_<Component>_<Type>`.
- Language: key `LBL_` trong `$languageStrings`, `JS_` trong `$jsLanguageStrings`; file đúng thư mục theo `$developerTeam` (R&D → `languages/<locale>/<Module>.php`).
- Migration tên `YYYY.MM.DD.HH.mm.ss_Name.php`, idempotent; field mới qua `BlocksAndFieldsRegister` (thiếu → HIGH), không raw SQL.
- JS: `app.request.post/get`, không `$.ajax/$.post/$.get`; controller `<Module>_<View>_Js` đúng class cha.
- PHP 8.3: kiểu tham số/trả về, thứ tự thành phần class (C1), kiểm trước khi gọi (P).
- Dead code, commented-out code, logic lặp, magic string thay vì hằng.

## Yêu cầu ticket — main

Mỗi REQ → tìm code trong diff, rồi trên `master` (MR trước của cùng ticket: `git log origin/master --grep '#<TICKET_ID>'`). Status theo SKILL Step 4.
- Field DB → `BlocksAndFieldsRegister` / migration + tpl Edit/Detail + luồng save.
- Thao tác UI → JS handler + action AJAX tương ứng.
- API ngoài → helper + nơi gọi.
- Thuần giao diện không kiểm được qua code → `not_verifiable`.

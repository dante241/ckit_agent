# Comment template (post lên GitLab MR)

Một template cho mọi kết quả. Lỗi chặn merge lên đầu; phần không chặn thu gọn trong `<details>`. Bỏ hẳn mục không có nội dung — không ghi "Không có". Mỗi lỗi: tiêu đề, `file:dòng`, hậu quả cụ thể, cách sửa — tối đa 4 dòng.

````markdown
## Code Review — MR !<N>

**Ticket:** [#<TICKET_ID>](<TICKET_URL>) — <TICKET_TITLE> | **Files:** <COUNT> | **+<ADD>/-<DEL>** | **Tier:** <S|M|L|XL> — <lý do ngắn>

**Kết luận:** <✅ Đạt — không có lỗi chặn merge<, đã merge> | ❌ Cần sửa <n> lỗi chặn merge | ⚠️ Gate FAIL>

### So sánh với review trước
<!-- chỉ khi có $PREVIOUS_ISSUES -->
- :white_check_mark: Đã fix: <n> — <liệt kê ngắn ~~#1 tiêu đề~~>
- :warning: Chưa fix: <n> — <số thứ tự, không mô tả lại>
- :new: Mới: <n>

### Lỗi chặn merge (<n>)

#### :rotating_light: CRITICAL
1. **<Tiêu đề>** — `<file>:<line>`
   <Hậu quả: input nào gây ra, sai gì>. **Sửa:** <cách sửa>.

#### :warning: PERFORMANCE
2. **<Tiêu đề>** — `<file>:<line>`
   <Query/vòng lặp nào, quy mô ảnh hưởng>. **Sửa:** <cách tối ưu>.

#### :orange_circle: HIGH
3. **<Tiêu đề>** — `<file>:<line>`
   <Mô tả>. **Sửa:** <cách sửa>.

### Yêu cầu ticket: ✅ <x>/<total> done<, ⚠️ <y> partial, ❌ <z> missing, 🔄 <c> đổi so với ticket, ❓ <w> không kiểm được>
<!-- liệt kê CHỈ REQ khác done; tất cả done thì chỉ giữ dòng tiêu đề -->
- ⚠️ **REQ-02** <nguyên văn yêu cầu> — có `<file:line>`, thiếu: <gap>
- ❌ **REQ-03** <nguyên văn yêu cầu> — không thấy code trong diff lẫn master
- 🔄 **REQ-04** <nguyên văn yêu cầu> — MR đổi thành <hành vi mới> theo <lý do trong mô tả MR>; cập nhật mô tả ticket

### Gate tự động
- Lint PHP 8.3 + PHPStan 2.2.17 (merge-result vào master): <`PASS` | `FAIL` — n lỗi, đã liệt kê ở trên | `SKIP` (không có file PHP)><; domains: n/10 lỗi có sẵn>
- File ngoài gate, đã review tay: <danh sách>
- Release pick (dự báo, không chặn merge): <`CLEAN` | `NOISE-ONLY` | `CONFLICT (n file)`: file + commit master liên quan | `SKIP (<lý do>)`>

<details>
<summary>Không chặn merge: <n> MEDIUM, <m> LOW</summary>

**MEDIUM**
4. **<Tiêu đề>** — `<file>:<line>` — <mô tả 1–2 dòng> (`rule://<name>` <mục>)

**LOW**
5. **<Tiêu đề>** — `<file>:<line>` — <mô tả 1 dòng>

</details>

<details>
<summary>Phạm vi đã review</summary>

- Mục tiêu MR: <1–2 câu nghiệp vụ>
- Business rule chính: <BR ngắn, 1 dòng mỗi rule>
- Rule đã áp dụng: <tên rule trong $RULES_CONTEXT>; EP khớp: <EP-NNN | 0>
- Knowledge: <file đã đối chiếu | không áp dụng>

</details>

---
:robot: Reviewed by Dante
````

Post: ghi comment ra `$D/comment.md` rồi
```bash
glab mr comment <N> --repo $REPO --message "$(cat $D/comment.md)"
```

---
description: "Core CloudGO dev rules áp dụng mọi việc — file-separation, brace K&R + attribution comment (PHP/JS/CSS/TPL), naming, error-pattern gate, bảng TTSR. Always-on."
alwaysApply: true
---

# CloudGo Development Rules — Core

## Path-scoped sibling rules

TTSR rules below auto-load on edit and are listed nowhere else; when coding OR reviewing a matching file, `read rule://<name>` yourself. Keep this table in sync with each rule's frontmatter `scope`.

| File | Áp dụng cho (code + review) |
|------|--------------------|
| `security-rules`, `php83` (mã C/F/P/V/E/R/S — review trích mã), `phpstan` (gate trước khi xong/commit) | `**/*.php`, `**/*.inc`, `**/*.service`; phpstan thêm `tools/phpstan/**`, `tools/composer.*` |
| `performance-rules` | như trên — chỉ khi edit có SQL keyword, `pquery(`/`->query(`/`getInstanceById(`/`getQuery(`, hoặc vòng lặp |
| `modern-php` | `*.php` trong `modules\|include\|includes\|domains\|integrations\|api\|cron/**` — chỉ khi edit thêm lời gọi thư viện legacy/bị cấm (curl, HTTP_Request, log4php, PHPExcel, JWT, mysqli, `require_once`…) |
| `domain-glue` | `*.php` trong `modules\|api\|include/Webservice\|include/Webhooks/**` — chỉ khi edit dùng namespace `CloudGo\` hoặc gọi `<Domain>::xxxService(` |
| `domain-architecture` | `domains/**/*.php`, `integrations/**/*.php` |
| `domain-php` | `domains/**/*.php` |
| `domain-service` / `domain-repository` / `domain-gateway` | `domains/**/*Service.php` / `*Repository.php` / `*Gateway.php`; gateway thêm `integrations/**/*.php` |
| `domain-composition-root` | `domains/Social/src/Social.php`, `domains/**/Channel/**/*Channel.php` |
| `domain-tests` | `domains/**/tests/**/*.php` |
| `migration-rules` | `modules/CPMigration/migrations/**` |
| `action-rules` / `view-rules` | `modules/*/actions/*.php` / `modules/*/views/*.php` |
| `helper-rules` | `modules/*/helpers/*.php`, `modules/*/models/*.php` |
| `field-register-rules` | `modules/*/BlocksAndFieldsRegister*.php` |
| `handler-rules` | `modules/*/handlers/*.php`, `modules/*/HandlersRegister.php` |
| `cron-rules` | `cron/modules/**/*.service`, `modules/*/crons/*.php` |
| `settings-config-rules` | `modules/Settings/Vtiger/views/*Config.php`, `modules/Settings/Vtiger/actions/Save*Config.php` |
| `webhook-rules` | `include/Webhooks/*.php`, `include/EntryPoints/*.php` |
| `report-rules` | `modules/Reports/custom/*.php` |
| `api-connector-rules` (connector legacy) | `include/Webservice/**/*.php`, `modules/CP*Integration/**/*.php` |
| `api-v1` (nhánh `feature/cloudgo-crm-api-v1`) | `include/Webservice/V1/**/*.php`, `include/Webservice/V1/**/*.md` |
| `css-rules` | `**/*.css`, `**/*.tpl` |
| `language-rules` | `languages/**/*.php` |

**[MANDATORY khi review] Rule code = tiêu chí review.** Review/audit bất kỳ diff (MR, `/review-pr`, `code-reviewer`, validator, subagent) → TRƯỚC khi đánh giá, `read rule://<name>` cho MỌI rule có glob khớp file bị đổi; `scope` chỉ quyết định lúc rule tự nạp — cấm bác finding vì "rule chỉ áp dụng khi sửa code". Vi phạm brace/style/security/performance là finding.

## Error Patterns (MANDATORY check)

- Trước khi code hoặc review PHP: grep diff / code bị chạm theo các dòng `Trigger` trong `rule://error-patterns`, đọc và áp các entry khớp. Reviewer trong `/review-pr` nhận sẵn các entry khớp qua `$EP_HITS`.
- Sau khi fix bug mới: hỏi user có thêm entry vào `error-patterns` không.

## ⚠️ File Separation Rules (MANDATORY — NON-NEGOTIABLE)

No hook enforces this — check it yourself before finishing and when reviewing.

1. **NO INLINE CSS/JS** in PHP or TPL files.
2. **NO HTML IN PHP**: markup lives in `.tpl`; PHP views only set data and call templates.
3. Locations: CSS **always** `modules/<Module>/resources/<ViewName>.css`; JS core views (List/Edit/Detail) `layouts/v7/modules/<Module>/resources/<ViewName>.js`, custom views `modules/<Module>/resources/<ViewName>.js`; TPL core `layouts/v7/modules/<Module>/<ViewName>.tpl`, custom `modules/<Module>/tpls/<ViewName>.tpl`.

## Style & Comments (PHP/JS/CSS/TPL)

### Brace Style

- **K&R, NOT PSR-12 Allman**: `{` on the same line for class, method/function, control blocks. `else`/`elseif`/`catch`/`finally` on their **OWN line** after `}` — never copy legacy cuddled `} else`. One-line guards (`if (x) { a(); } else { b(); }`) may stay inline.
- Tabs; keep the file's existing line endings (some are `\r\n`).
- Subagent output defaults to Allman → before commit grep the diff for lone `{` lines, cuddled `} else|catch|finally`, duplicate `@author`; never trust a subagent's self-report.

### Modification Tracking Comments

**No ticket / plan / phase / finding numbers in comments** — the general code rule (`/feature` included). Exception: `/cook` works on one ticket and uses the ticket-ID comment format `cook.md` defines (`// #NNNNN: Added/Modified by …`) — follow it there. By ownership of the touched class/function:

- New function, class you own → plain 1-line description. Editing a function you wrote → no comment.
- New function in someone else's class → first docblock line `Added by <Name> on <DATE> - <REASON>`; rewriting most of someone else's function → `Modified by <Name> on <DATE> - <REASON>`. Plain text, never an `@` tag, above other description/tags; no docblock → add one; later attributions add a line below; no `End`.
- A few lines inside someone else's function → `// Modified by <Name> on <DATE> - <REASON>` above them, closed by `// End <Name>` (adjacent to a following `}`). CSS `/* … */`, TPL `{* … *}` same form; JS docblock attribution goes in JSDoc.
- Owner = file's `@author` / `Author:` header; no header or multi-author → `git blame` the function, never assume. New file → add header, you own it.
- Comments in **English** (rewrite touched legacy Vietnamese ones), **≤ 2 lines** per block (`@` tags excluded), stating meaning/invariant — never chat decisions or tradeoffs.

## General Principles

- YAGNI / KISS / DRY. **Framework First**: use VTiger patterns; avoid reinventing.
- **File Size**: keep under 200 lines; split into focused modules.
- **Edit, Don't Duplicate**: update existing files; no "enhanced" copies.
- `php -l` after every PHP file; `code-reviewer` agent after every implementation.
- Run the narrowest useful test first, then broaden.
- **Hạn chế sửa core tối đa** — không có giải pháp ngoài sửa core thì phải hỏi Leader chốt phương án trước.

### Pre-commit / Pre-push

- Conventional commit messages, no AI references. Lint before commit, tests before push.
- Commits focused on the actual change — no unrelated debug code (e.g. the `return true;` in `Users::doLogin()`).
- GitLab remote is `git.onlinecrm.vn`; use `gitlab-mr` for MRs.

## Quick Reference

### View Base Classes (CRITICAL — pick correctly BEFORE writing the view)

- Core List/Edit/Detail of an entity module → `Vtiger_Index_View` (or `Vtiger_List/Edit/Detail_View`), TPL `layouts/v7/modules/<Module>/`, custom JS/CSS via `getHeaderScripts()`/`getHeaderCss()`.
- Settings page → `Settings_Vtiger_Index_View` (auto `isAdminUser()`), TPL `layouts/v7/modules/Settings/<Module>/`.
- Anything else (Config, custom page, dashboard, landing, report) → **`CustomView_Base_View`**, TPL `modules/<Module>/tpls/<ViewName>.tpl` via `$viewer->display()`; auto-loads `modules/<Module>/resources/<ViewName>.{js,css}`. Details: `skill://view` `references/custom-view-base.md`.

### Naming Conventions

- PHP class `<Module>_<Component>_<Type>` in file `<Component>.php` (no type suffix); method camelCase + verb (`get*`/`set*`/`is*`/`has*`/`can*`; migration `up`/`down`); variable camelCase; constant UPPER_SNAKE.
- Module: singular English noun, PascalCase (`TourBooking`). Field / DB column: noun or adjective, snake_case (`is_primary`). Picklist field: module prefix + plural noun (`tour_types`); picklist value / array key: lowercase snake_case (`new_customer`).
- JS controller `<Module>_<View>_Js`. CSS/JS/TPL file: PascalCase noun (`EditView.js`). HTML id/class kebab-case, CSS class kebab-case; input `name` = field name. Language key `LBL_UPPER_SNAKE` / `JS_`.

### Request Flow and Layers (MANDATORY)

`Trigger → Glue → Business → Data`. Find the glue file from the trigger, then follow the calls (`codegraph callees|callers <Class>::<method>`; method inherited from a `Vtiger_*` parent → `lsp`) to the layer the change belongs in. Codegraph does not see `.tpl`, JS `mode` → action, `$…Config` globals of `config_override.php`, `vtiger_config` keys or channel/event name strings: `grep` those.

- **Glue** = action, view, event handler, cron service, queue job, webhook, entry point, API handler. It casts input, checks permission, calls Business and shapes the response. No business rule (validation of what is allowed included), no calculation, no SQL.
- **Business** = `<Domain>::xxxService()` when the feature lives under `domains/` (`rule://domain-glue`); otherwise `<Module>_Logic_Helper` (`helpers/Logic.php`, create it when the module has none).
- **Data** = `<Module>_Data_Helper`, or the domain's Repository: the only place with SQL. Glue never calls Data directly.
- A request that names a glue file ("fix it in the handler / action") still puts the rule in Business; the glue file gets at most the call.

Request → module. A request rarely names a file or a URL; start from what it does give:

| The request gives | First step |
|---|---|
| MR number | the MR diff (`mr://<iid>/diff`) lists the files; no location search |
| Ticket number or title | the `[Area - Screen]` tag and the screen names are business terms → term lookup below |
| Screenshot | a label visible in it → `grep -rlF '<label>' languages/vn_vn/` (file name = module), then the tpl that prints that key |
| Business term only | term lookup below |
| Error text or log line | the file and line in the trace |

Term lookup: column 3 of `docs/knowledge/INDEX.md` §1 (module → knowledge file → Vietnamese label and everyday terms); not there → `displayNameVn` in `include/Extensions/CustomModules.php`, then `grep -rlF '<term>' languages/vn_vn/`. Terms in daily use that are not the module's label:

- Chathub, tin nhắn, hội thoại, bình luận Facebook/Zalo, Zalo OA, fanpage → `modules/CPSocialIntegration/` (screens: `tpls/Social*.tpl` + `resources/Social*`), business in `domains/Social/` and the module's `helpers/`, inbound `include/Webhooks/{Facebook,Zalo,IndividualZalo}Connector.php`. Not `CPNotifications` (bell notifications), not `ModComments` (comments on a CRM record).
- KH thô, Data thô → `CPTarget` · Tài khoản tiền → `CPAssetAccount` · Form Zalo Ads → `CPZaloAdsForm`
- Tổng đài, Call Center → `modules/PBXManager/` + `include/Webhooks/<Vendor>Connector.php` · Lập lịch cron → `modules/Settings/CronTasks/` · Hàng đợi → `modules/CPQueue/Jobs/`

Module known, change touches business behaviour (status, handler side effect, cross-module flow) → read that module's file from `docs/knowledge/INDEX.md` §1 first (§2 when several modules are involved): it holds rules, side effects and known traps the code does not state. Files, methods and callers come from `codegraph`, not from those files.

Trigger → glue file (the dispatcher `includes/main/WebUI.php` is encoded, so this mapping cannot be read from code):

| Trigger | Glue file |
|---|---|
| `index.php?module=<M>&action=<A>&mode=<m>` | `modules/<M>/actions/<A>.php`, method `<m>`; module has no such file → `modules/Vtiger/actions/<A>.php` |
| `index.php?module=<M>&view=<V>` | `modules/<M>/views/<V>.php` (same fallback), then its tpl |
| `…&parent=Settings` | the same paths under `modules/Settings/<M>/`, fallback `modules/Settings/Vtiger/` |
| Record save / delete | `modules/Vtiger/actions/Save.php` / `Delete.php` → `CRMEntity` fires `vtiger.entity.*` → handler class named in `modules/<M>/HandlersRegister.php` |
| `webhook.php?name=<X>` / `entrypoint.php?name=<X>` | `include/Webhooks/<X>.php` / `include/EntryPoints/<X>.php` |
| `api/IntegrationAPI/<Platform>/<action>`; `api/<Name>Api.php` | `include/Webservice/<Platform>ApiHandler.php`; `include/Webservice/<Name>ApiHandler.php` |
| Scheduler | `vtiger_cron_task.handler_file` → `cron/modules/<M>/<Name>.service` |
| Button or form in the browser | `modules/<M>/resources/<View>.js` (custom view) or `layouts/v7/modules/<M>/resources/<View>.js` (core view) → `app.request.post({module, action, mode})` → the action row above |
| Core List / Detail / Edit screen | `layouts/v7/modules/<M>/<Name>.tpl`, fallback `layouts/v7/modules/Vtiger/`; extra tpl and js of the form in `modules/<M>/custom/{EditView,DetailView}.php` (`$displayParams`) |
| Open or export a report | `vtiger_report.custom_handler_file` → `modules/Reports/custom/<Name>ReportHandler.php` |
| Queue job | `modules/CPQueue/Jobs/<Name>.php` |
| Call out to an external platform | `modules/CP<X>Integration/channels/<Channel>.php` |

Older business code also sits in `<Module>_*_Model` classes and `include/utils/<X>Utils.php`; when the call chain ends there, change it there.

A change is rarely one file. Screen change: `resources/<View>.js|css` + `tpls/<View>.tpl` + both `languages/` files. Backend change: the glue file + its helper. New column: the field register or a migration.

Other locations: downloaded PHP libs `libraries/` (strip LICENSE/examples/demo) · shared CSS/JS libs `resources/`.

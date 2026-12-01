---
description: "Helper Data/Logic + Model (modules/<Module>/helpers, models): tầng Business và Data của module, SQL chỉ ở Data helper, decodeUTF8, transaction, không tạo model rỗng. Auto-load (TTSR) khi sửa file khớp."
scope: "tool:edit(modules/*/helpers/*.php), tool:write(modules/*/helpers/*.php), tool:edit(modules/*/models/*.php), tool:write(modules/*/models/*.php)"
condition: ".*"
---

# Helpers and Models — `modules/<Module>/helpers/`, `modules/<Module>/models/`

Auto-loads when editing a helper or model; also the review checklist for these files. Layers: `rule://cloudgo-development-rules` § Request Flow and Layers. SQL style and soft-delete joins: `rule://php-conventions`. Details: skills `database`, `module`.

## Position in the chain

`Glue (action, view, handler, cron, webhook) → Logic helper → Data helper`.

- `Logic.php` is `<Module>_Logic_Helper`, the module's Business layer: rules, validation, calculation, orchestration. It is what glue calls, and it gets its data through the Data helper.
- `Data.php` is `<Module>_Data_Helper`, the Data layer: queries only, returns rows, takes no business decision. Only the Logic helper calls it.
- When the feature lives under `domains/` (`rule://domain-glue`), new business logic goes into the domain service, not into this module's Logic helper.
- Both helpers are classes of static methods; no `getInstance()` singleton.
- New SQL goes into the Data helper. A Logic helper that already runs `pquery` inline is existing practice, not a pattern to extend.

## Database calls

- `decodeUTF8()` every row returned by `fetchByAssoc()`.
- `pquery()` returns `false` on failure and does not throw: check the result before reading it.
- Transactions are `startTransaction()` … `completeTransaction()`. There is no `rollbackTransaction()`; to roll back, call `$adb->database->FailTrans()` before `completeTransaction()`.
- A table without AUTO_INCREMENT gets its id from `$adb->getUniqueID('<table>')` before the INSERT.

## Models

- Add `models/<Record|Module|ListView|DetailView>.php` only to override a method. A missing class falls back to its `Vtiger_*_Model` parent, so an empty subclass adds nothing.

Exemplars: `modules/CPMasterPlan/helpers/Data.php`, `modules/CPAdvertisingAccount/models/Record.php`.

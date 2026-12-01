---
description: "BlocksAndFieldsRegister (modules/<Module>/BlocksAndFieldsRegister*.php): field tạo qua BFR + Quick Repair, uitype/typeofdata/columntype khớp nhau, thuộc tính Quick Repair không sync. Auto-load (TTSR) khi sửa file khớp."
scope: "tool:edit(modules/*/BlocksAndFieldsRegister*.php), tool:write(modules/*/BlocksAndFieldsRegister*.php)"
condition: ".*"
---

# Field Register — `modules/<Module>/BlocksAndFieldsRegister.php`

Auto-loads when editing a field register; also the review checklist for these files. Full entry (all keys), picklist and reference recipes: skill `field`, `references/field-creation.md`.

- **This file creates the field.** Quick Repair reads it and writes `vtiger_field` plus the column. Never create a field with a migration, `ALTER TABLE` or `$block->addField()`.
- **No comments.** Layout Editor rewrites this file and drops every comment, so attribution comments do not belong here.
- **New entry:** copy an entry of the same kind from a real register, then change it. Do not pick a uitype from public vtiger docs.
- **Always declare `columntype`.** Without it the column becomes `VARCHAR(100)`.
- **`typeofdata` matches `columntype`:** `I~` / `N~` / `NN~` for int and decimal columns, `D~` / `DT~` for date and datetime, `V~` for varchar and text. An int column with `V~` saves `''` and fails the INSERT under MySQL strict mode.
- **uitype:** dropdown is 16 (not 15), datetime is 70 (not 50), a reference to another module is 10 with `int(11)` + `I~O`, and 19 is `mediumtext`.
- **Existing field:** Quick Repair syncs block, sequence, presence, `typeofdata`, default value and the view flags, and only widens a `columntype`. It does not sync `uitype`, `fieldlabel`, `columnname` or `tablename`: change those with a migration (`UPDATE vtiger_field`) and keep this file in step.
- **Picklist values** come from a migration calling `createPicklistValues()` with `$isRunBeforeQuickRepair = false`, because Quick Repair creates the picklist table.
- **After the edit,** tell the user to run Quick Repair.

Exemplar: `modules/CPMasterPlan/BlocksAndFieldsRegister.php`.

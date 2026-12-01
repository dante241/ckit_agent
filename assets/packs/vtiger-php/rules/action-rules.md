---
description: "Action controller (modules/<Module>/actions): HandleAjax + exposeMethod, controller mỏng, validateWriteAccess, emit rồi return. Auto-load (TTSR) khi sửa file khớp."
scope: "tool:edit(modules/*/actions/*.php), tool:write(modules/*/actions/*.php)"
condition: ".*"
---

# Action Controllers — `modules/<Module>/actions/`

Auto-loads when editing an action; also the review checklist for these files. Full template and frontend call: skill `action`.

- **One file per module.** Add a mode to the existing `HandleAjax.php`. Create a standalone action only when HandleAjax does not fit.
- **Whitelist modes.** Register each mode with `$this->exposeMethod('<mode>')` in the constructor and dispatch through `isMethodExposed()` + `invokeExposedMethod()`. Never dispatch with `method_exists($this, $mode)`: it opens every method of the class to the URL.
- **Thin controller.** A mode casts its request params, calls the module helper and wraps the result. No SQL and no data-processing loop here; they belong in `helpers/` (`rule://helper-rules`).
- **Write access.** The inherited `validateRequest()` only checks read access. An action that changes data overrides it with `$request->validateWriteAccess()`.
- **Permission.** `checkPermission()` throws `AppException` when access is denied. Returning without a check opens the action to every logged-in user, which is acceptable only for public lookups.
- **JSON only.** Answer through `Vtiger_Response` (`setResult` / `setError`), then `emit()` and `return`: `emit()` does not exit.

Exemplar: `modules/CPAddress/actions/HandleAjax.php`.

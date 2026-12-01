---
description: "Action controller (modules/<Module>/actions): glue mỏng Action → Logic → Data, HandleAjax + exposeMethod, validateWriteAccess, emit rồi return. Auto-load (TTSR) khi sửa file khớp."
scope: "tool:edit(modules/*/actions/*.php), tool:write(modules/*/actions/*.php)"
condition: ".*"
---

# Action Controllers — `modules/<Module>/actions/`

Auto-loads when editing an action; also the review checklist for these files. Layers and how a request reaches this file: `rule://cloudgo-development-rules` § Request Flow and Layers. Full template and frontend call: skill `action`.

- **Glue only: Action → Logic → Data.** A mode casts its request params, calls `<Module>_Logic_Helper` (or `<Domain>::xxxService()` when the feature lives under `domains/`) and wraps the result. No business rule, no validation of what is allowed, no data-processing loop and no SQL here, and no direct call to `<Module>_Data_Helper`.
- **The change you were asked for is probably not in this file.** A new rule or calculation goes into the Logic helper or domain service (create `helpers/Logic.php` when the module has none); this file gains only the mode that calls it.
- **One file per module.** Add a mode to the existing `HandleAjax.php`. Create a standalone action only when HandleAjax does not fit.
- **Whitelist modes.** Register each mode with `$this->exposeMethod('<mode>')` in the constructor and dispatch through `isMethodExposed()` + `invokeExposedMethod()`. Never dispatch with `method_exists($this, $mode)`: it opens every method of the class to the URL.
- **Write access.** The inherited `validateRequest()` only checks read access. An action that changes data overrides it with `$request->validateWriteAccess()`.
- **Permission.** `checkPermission()` throws `AppException` when access is denied. Returning without a check opens the action to every logged-in user, which is acceptable only for public lookups.
- **JSON only.** Answer through `Vtiger_Response` (`setResult` / `setError`), then `emit()` and `return`: `emit()` does not exit.

Exemplars: `modules/CPAddress/actions/HandleAjax.php` for the mode whitelist (its direct Data helper call is older code, not the pattern); `modules/CPMasterPlan/actions/HandleAjax.php` `saveProjectAllocation()` for a mode that only calls the Logic helper.

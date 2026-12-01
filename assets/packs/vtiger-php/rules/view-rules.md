---
description: "View controller (modules/<Module>/views): display() vs view(), ViewAjax theo mode, chỉ trả HTML, checkPermission, gọi parent ở preProcess/postProcess. Auto-load (TTSR) khi sửa file khớp."
scope: "tool:edit(modules/*/views/*.php), tool:write(modules/*/views/*.php)"
condition: ".*"
---

# View Controllers — `modules/<Module>/views/`

Auto-loads when editing a view; also the review checklist for these files. Which base class to extend: `rule://cloudgo-development-rules` § View Base Classes. Templates and lifecycle: skill `view`.

- **Render call follows the base class.** `CustomView_Base_View` renders with `$viewer->display('modules/<Module>/tpls/<ViewName>.tpl')`. A core view (`Vtiger_Index_View` and its List/Edit/Detail children) renders with `$viewer->view('<Name>.tpl', $moduleName)` from `layouts/v7/modules/<Module>/`.
- **Modals and fragments** go into the module's existing `views/ViewAjax.php` as a new `mode`. Create that file only when the module has none.
- **HTML only.** A view never returns JSON; that is an action (`rule://action-rules`).
- **Permission.** `checkPermission()` throws `AppException` when access is denied. `Vtiger_BasicAjax_View::checkPermission()` takes no parameter, and an override must keep that signature.
- **Call the parent** in every override of `preProcess()`, `postProcess()`, `getHeaderScripts()` and `getHeaderCss()`.
- **No SQL here.** The view reads through a helper or model and assigns the result to the template.

Exemplars: `modules/CPMasterPlan/views/MasterPlanView.php` (custom page), `modules/CPMasterPlan/views/ViewAjax.php` (modal modes), `modules/CPProjectBoard/views/List.php` (core List).

---
description: "Trang cấu hình admin (modules/Settings/Vtiger/views/*Config.php, actions/Save*Config.php): BaseConfig_View, Basic_Action + validateWriteAccess, Config_Model, migration menu, label ở Vtiger.php. Auto-load (TTSR) khi sửa file khớp."
scope: "tool:edit(modules/Settings/Vtiger/views/*Config.php), tool:write(modules/Settings/Vtiger/views/*Config.php), tool:edit(modules/Settings/Vtiger/actions/Save*Config.php), tool:write(modules/Settings/Vtiger/actions/Save*Config.php)"
condition: ".*"
---

# Admin Config Pages — `modules/Settings/Vtiger/`

Auto-loads when editing a Settings config view or its save action; also the review checklist for these files. Layers and how a request reaches this file: `rule://cloudgo-development-rules` § Request Flow and Layers. Full recipe: skills `config`, `vtiger-add-settings-config-page`.

A page is four files with one name: `views/<Name>Config.php`, `actions/Save<Name>Config.php`, `tpls/<Name>Config.tpl`, `resources/<Name>Config.js` (optional `.css`).

- **View** extends `Settings_Vtiger_BaseConfig_View`. It loads `resources/<Name>Config.js` and `.css` by view name, so do not override `getHeaderScripts()`. Render with `$viewer->display('modules/Settings/Vtiger/tpls/<Name>Config.tpl')`.
- **Action** extends `Settings_Vtiger_Basic_Action`, exposes its modes with `exposeMethod()`, and overrides `validateRequest()` with `$request->validateWriteAccess()`.
- **Admin gate is inherited.** Do not override `checkPermission()` on a system config page.
- **Persist through** `Settings_Vtiger_Config_Model::saveConfig($category, $array)` and `loadConfig($category, true)`. Do not query `vtiger_config` by hand. Runtime readers go through a `<Module>_Config_Helper` with a static cache.
- **Validate on the server, outside the action.** What a config value may be (required, format, allowed range) is a method of the module that owns the config (`<Module>_Config_Helper` or its Logic helper); the save action casts the input, calls it, and answers `['success' => false, 'error' => …]` without writing when it fails. Save actions that validate inline are existing practice, not a pattern to extend; a page with no owning module keeps the check in a private method of the action. The JS check is only a convenience.
- **Menu entry** is a migration calling `$this->createSystemConfig('LBL_<NAME>_CONFIG', '<block label>', 'index.php?module=Vtiger&parent=Settings&view=<Name>Config')`.
- **Labels** go into `languages/{en_us,vn_vn}/Vtiger.php`, each key inside the right array (`rule://language-rules`).

Exemplar: the `SSOIntegrationConfig` set (`views/SSOIntegrationConfig.php`, `actions/SaveSSOIntegrationConfig.php`, `tpls/`, `resources/`).

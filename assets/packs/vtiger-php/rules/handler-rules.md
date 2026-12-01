---
description: "Event handler (modules/<Module>/handlers, HandlersRegister.php): glue mỏng gọi Logic helper / domain service, tên class = $handlerName, kiểm module trước, before* throw để chặn, after* try/catch. Auto-load (TTSR) khi sửa file khớp."
scope: "tool:edit(modules/*/handlers/*.php), tool:write(modules/*/handlers/*.php), tool:edit(modules/*/HandlersRegister.php), tool:write(modules/*/HandlersRegister.php)"
condition: ".*"
---

# Event Handlers — `modules/<Module>/handlers/`, `HandlersRegister.php`

Auto-loads when editing a handler or its register; also the review checklist for these files. Layers and how a save reaches this file: `rule://cloudgo-development-rules` § Request Flow and Layers. Event list and `VTEntityData` methods: skill `handler`.

- **Glue only.** A handler branch decides *when* something runs (which event, which module, new or update) and then calls the business layer: `<Domain>::xxxService()` when the feature lives under `domains/`, otherwise `<Module>_Logic_Helper`. The rule itself, its calculation and any SQL live there, never in the handler.
- **The change you were asked for is probably not in this file.** A new check or side effect is a method in the Logic helper or domain service; the handler gains one call to it.
- **Names line up.** The class name equals the file basename and `$handlerName` in `HandlersRegister.php`. The class extends `VTEventHandler`.
- **Signature stays untyped:** `function handleEvent($eventName, $entityData)`. A typed override is a fatal "must be compatible" error.
- **Check the module first.** A handler fires for every module: `if ($entityData->getModuleName() != '<Module>') return;` is its first line.
- **Before events block by throwing.** Never wrap a `before*` branch in `try/catch`; that swallows the block.
- **After events must not break the save.** Wrap `after*` work in `try/catch (Throwable $e)` and log it.
- **Keep it light.** The handler runs inside the save or delete. Slow work (external API, bulk updates) goes to a queue job (`rule://cron-rules`).
- **Ids:** `(int) $entityData->getId()`; it is empty in `beforesave` of a new record. Use `isNew()` to tell create from update.
- **Relations:** there is no link or unlink event. Add static `relationLinked()` / `relationUnlinked()` to the handler class instead.
- **After changing `HandlersRegister.php`,** tell the user to run Quick Repair; the events are not registered until then.

Exemplar: `modules/CPMasterPlan/handlers/CPMasterPlanHandler.php` (`aftersave` calls `CPMasterPlan_Logic_Helper::saveProjectAllocation()`), with `modules/CPMasterPlan/HandlersRegister.php`.

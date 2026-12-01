---
description: "Event handler (modules/<Module>/handlers, HandlersRegister.php): tên class = $handlerName, kiểm module trước, before* throw để chặn, after* try/catch, việc nặng đưa vào queue. Auto-load (TTSR) khi sửa file khớp."
scope: "tool:edit(modules/*/handlers/*.php), tool:write(modules/*/handlers/*.php), tool:edit(modules/*/HandlersRegister.php), tool:write(modules/*/HandlersRegister.php)"
condition: ".*"
---

# Event Handlers — `modules/<Module>/handlers/`, `HandlersRegister.php`

Auto-loads when editing a handler or its register; also the review checklist for these files. Event list and `VTEntityData` methods: skill `handler`.

- **Names line up.** The class name equals the file basename and `$handlerName` in `HandlersRegister.php`. The class extends `VTEventHandler`.
- **Signature stays untyped:** `function handleEvent($eventName, $entityData)`. A typed override is a fatal "must be compatible" error.
- **Check the module first.** A handler fires for every module: `if ($entityData->getModuleName() != '<Module>') return;` is its first line.
- **Before events block by throwing.** Never wrap a `before*` branch in `try/catch`; that swallows the block.
- **After events must not break the save.** Wrap `after*` work in `try/catch (Throwable $e)` and log it.
- **Keep it light.** The handler runs inside the save or delete. Slow work (external API, bulk updates) goes to a queue job (`rule://cron-rules`).
- **Ids:** `(int) $entityData->getId()`; it is empty in `beforesave` of a new record. Use `isNew()` to tell create from update.
- **Relations:** there is no link or unlink event. Add static `relationLinked()` / `relationUnlinked()` to the handler class instead.
- **After changing `HandlersRegister.php`,** tell the user to run Quick Repair; the events are not registered until then.

Exemplars: `modules/CPMasterPlan/handlers/CPMasterPlanHandler.php`, `modules/CPMasterPlan/HandlersRegister.php`.

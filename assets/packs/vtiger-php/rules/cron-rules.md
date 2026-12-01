---
description: "Cron service (cron/modules/<Module>/*.service, modules/<Module>/crons): file service mỏng, logic ở model/helper, đăng ký bằng migration createCronjob, cô lập lỗi từng bản ghi. Auto-load (TTSR) khi sửa file khớp."
scope: "tool:edit(cron/modules/**/*.service), tool:write(cron/modules/**/*.service), tool:edit(modules/*/crons/*.php), tool:write(modules/*/crons/*.php)"
condition: ".*"
---

# Cron Services — `cron/modules/<Module>/<Name>.service`

Auto-loads when editing a cron service; also the review checklist for these files. Layers and how the scheduler reaches this file: `rule://cloudgo-development-rules` § Request Flow and Layers. Cron versus queue, frequencies and the queue consumer: skill `cron`.

- **Glue only: the service file is a thin wrapper:** `vimport('includes.runtime.Globals');` and one static call into the business layer: `<Domain>::xxxService()` when the feature lives under `domains/`, otherwise the module's Logic helper (older services call a `<Module>_Service_Model`). No rule, loop or SQL in the `.service` file.
- **The change you were asked for is probably not in this file.** What the job does is changed in the class the service calls.
- **Register with a migration** calling `$this->createCronjob($name, $frequencySeconds, $moduleName, $handlerFile)` (`rule://migration-rules`). A service without that row never runs.
- **Isolate each record.** Wrap the per-record work in `try/catch (Throwable $e)` and log, so one bad record does not stop the batch.
- **Bound the batch.** Select with a `LIMIT` and process in chunks; a queue consumer handles at most one batch per run.
- **`run_by` decides who runs it.** `vtigercron.php` skips rows with `run_by = 'Supervisor'`; a queue consumer must be a Supervisor row, a scheduled task must not.
- **Ask before choosing** between a scheduled cron and a queue when the user has not said how often the job runs or how many records it touches.

Exemplars: `cron/modules/CPSocialIntegration/SyncZaloGroupInfo.service`, `modules/CPMigration/migrations/2026.06.22.12.35.00_SyncZaloGroupInfoCron.php`.

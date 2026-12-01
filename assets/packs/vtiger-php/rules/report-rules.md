---
description: "Report handler cố định (modules/Reports/custom): kế thừa BaseFixedReportHandler, 3 hàm abstract, filter data_source, paging + total_count, decodeUTF8. Auto-load (TTSR) khi sửa file khớp."
scope: "tool:edit(modules/Reports/custom/*.php), tool:write(modules/Reports/custom/*.php)"
condition: ".*"
---

# Fixed Report Handlers — `modules/Reports/custom/`

Auto-loads when editing a report handler; also the review checklist for these files. Filter types, data types, charts and export: skill `report`.

- **Read the base class first:** `modules/Reports/custom/BaseFixedReportHandler.php` (table reports) or `BaseFixedChartReportHandler.php` (charts). A new fixed report extends one of them and `require_once`s it; these classes are not autoloaded.
- **Implement the abstract methods only:** `getConfiguredFilterFields()`, `getReportTableStructure()`, `getReportTableData($tableName, $pagingModel)`. A chart report adds `getReportChartSetting()`, `getReportChartOptions()` and `getReportChartData()`. Do not re-implement filtering, paging or cell formatting that the base class already does.
- **Filter `data_source`:** `'type' => 'reference'` with a module for CRM records (Users, Accounts…); `'type' => 'picklist'` with both `module` and `field` for a picklist.
- **Paging needs both halves:** `'paging' => true` on the table in the structure, and `total_count` next to `data` in what `getReportTableData()` returns.
- **Rows:** `decodeUTF8()` every `fetchByAssoc()` row.
- **Older handlers** in this directory that do not extend the base class are legacy; do not copy their structure into a new report.

Exemplars: `modules/Reports/custom/TicketSummaryByStatusReportHandler.php`, `modules/Reports/custom/ProjectWorkSummaryReportHandler.php`.

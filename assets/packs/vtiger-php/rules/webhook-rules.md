---
description: "Webhook + entry point (include/Webhooks, include/EntryPoints): chạy bằng quyền root admin nên tự xác thực, kiểm chữ ký, chống xử lý trùng, không echo dữ liệu request, exit sau khi trả lời. Auto-load (TTSR) khi sửa file khớp."
scope: "tool:edit(include/Webhooks/*.php), tool:write(include/Webhooks/*.php), tool:edit(include/EntryPoints/*.php), tool:write(include/EntryPoints/*.php)"
condition: ".*"
---

# Webhooks and Entry Points — `include/Webhooks/`, `include/EntryPoints/`

Auto-loads when editing a webhook connector or entry point; also the review checklist for these files. Layers and how a request reaches this file: `rule://cloudgo-development-rules` § Request Flow and Layers. Patterns per provider: skills `integration`, `callcenter`.

Both are classes extending `Vtiger_EntryPoint`, named after the file. URLs: `webhook.php?name=<Name>Connector&secret_key=<key>` and `entrypoint.php?name=<Name>`.

- **They run as the root admin user.** `webhook.php` and `entrypoint.php` set it when nobody is logged in, so record permission checks do not protect anything here.
- **A webhook** is reached only with the system `secret_key`. Still verify the provider's own signature when it sends one.
- **An entry point has no gate at all.** It authenticates the caller itself (signed token, shared key compared with `hash_equals`, or an IP whitelist) before reading or writing any data.
- **Never echo request data** or an exception message into HTML or a `<script>` block without escaping.
- **Expect retries.** Providers resend; make the handler idempotent (unique key on the provider's event or transaction id).
- **Log the payload, not the secrets:** no tokens, keys or signatures in logs.
- **Glue only.** The class authenticates, parses the payload and hands it to the business layer: `<Domain>::xxxService()` or a port such as `Social::feedParser()` when the feature lives under `domains/` (`rule://domain-glue`), otherwise the module's Logic helper or the provider's utils class. What happens to the event (rules, record updates, SQL) is decided there, never in the connector.
- **The change you were asked for is probably not in this file.** "When the webhook receives X, do Y" is a method of the service the connector already calls; follow the call chain to it.
- **Answer, then `exit`.**

Exemplars: `include/Webhooks/BankHubConnector.php` with `include/utils/BankHubUtils.php` (thin connector, work in the utils class), `include/Webhooks/CloudFoneConnector.php` (call center), `include/EntryPoints/HealthCheck.php` (self-authenticating entry point).

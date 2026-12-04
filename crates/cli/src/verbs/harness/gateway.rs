//! `8sync harness gateway` — deploy & verify the omp model-gateway config
//! (`~/.omp/agent/models.yml`): the 9router provider, models, API key, and the
//! `thinking.mode = anthropic-budget-effort` fix that stops the gateway 400'ing
//! Claude (notably sonnet-5) on `thinking:{type:adaptive}`.
//!
//! This file is the ONLY place omp learns the provider URL, models, and how to
//! serialize thinking. Model ROLE routing (which model for code/plan/smol) is a
//! separate layer — that lives in `~/.config/8sync/models.toml` via
//! `8sync harness model`.
//!
//! Parsing is line-based (no serde_yaml dep): the template format is fixed and
//! simple, so a `key: value` scan is robust and keeps the binary lean.
use anyhow::{bail, Result};
use std::path::Path;
use std::process::Command;

use crate::{assets, env_detect, ui};

/// Placeholder substituted at apply time. Must match the template asset.
const PLACEHOLDER: &str = "__NINE_ROUTER_KEY__";
/// Env var read for the key (keeps secrets out of shell history / git).
const ENV_KEY: &str = "NINE_ROUTER_KEY";
/// URL placeholder — the gateway base URL is NOT baked into the binary (keeps
/// internal infra IPs out of git/binary). Substituted at apply time.
const URL_PLACEHOLDER: &str = "__NINE_ROUTER_URL__";
/// Env var read for the gateway base URL (e.g. http://<host>:<port>/v1).
const ENV_URL: &str = "NINE_ROUTER_URL";
/// Images one request may carry for a Claude model reached through the gateway.
/// omp gives a provider it has no rule for 5 and, past that, swaps the oldest
/// image for a placeholder on every new one. That changes early history, so the
/// whole conversation is written to the prompt cache again each time. 90 is
/// omp's own limit for Anthropic models behind a non-official endpoint.
const CLAUDE_IMAGE_BUDGET: u32 = 90;

pub(crate) fn harness_gateway(env: &env_detect::Env, args: &[String]) -> Result<()> {
    let path = env.home.join(".omp/agent/models.yml");
    match args.first().map(String::as_str) {
        Some("apply") => apply(&path),
        Some("key") => match args.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            Some(k) => set_key(&path, k),
            None => {
                ui::warn("usage: ckit harness gateway key <KEY>");
                ui::info("or set the $NINE_ROUTER_KEY env var and run `ckit harness gateway apply`");
                Ok(())
            }
        },
        Some("url") => match args.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            Some(u) => set_url(&path, u),
            None => {
                ui::warn("usage: ckit harness gateway url <URL>");
                ui::info("or set the $NINE_ROUTER_URL env var and run `ckit harness gateway apply`");
                Ok(())
            }
        },
        Some("verify") => verify(&path),
        Some("status") | None => status(&path),
        Some(other) => {
            ui::warn(&format!("unknown gateway subcommand: {}", other));
            ui::info("try: ckit harness gateway apply | key <KEY> | url <URL> | verify | status");
            Ok(())
        }
    }
}

/// Show the current gateway config: provider URL, masked key, model count, and
/// whether the thinking-fix (`anthropic-budget-effort`) is in place.
fn status(path: &Path) -> Result<()> {
    ui::header("8sync harness gateway — omp model-gateway config");
    println!("  file: {}", path.display());
    let raw = std::fs::read_to_string(path).unwrap_or_default();
    if raw.is_empty() {
        println!();
        ui::warn("not deployed — omp has no 9router provider configured");
        ui::info("run: 8sync harness gateway apply");
        return Ok(());
    }
    let url = field(&raw, "baseUrl").unwrap_or("(missing)");
    let key = field(&raw, "apiKey").unwrap_or("(missing)");
    let n_models = raw.lines().filter(|l| l.trim_start().starts_with("- id:")).count();
    let fixed = raw.contains("anthropic-budget-effort");
    println!();
    println!("  provider : {}", url);
    println!("  apiKey   : {}", mask(key));
    println!("  models   : {}", n_models);
    println!("  thinking : {}",
        if fixed { "anthropic-budget-effort (OK — gateway-safe)".to_string() }
        else { "MISSING fix — sonnet-5 will 400. Run `gateway apply`.".to_string() });
    println!();
    ui::info("apply : 8sync harness gateway apply      (re-deploy from bundled template)");
    ui::info("key   : 8sync harness gateway key <KEY>  (rotate the API key in place)");
    ui::info("check : 8sync harness gateway verify     (ping sonnet-5 through the gateway)");
    ui::info("route : 8sync harness model              (which model for code/plan/smol)");
    Ok(())
}

/// Deploy `~/.omp/agent/models.yml` from the embedded template, substituting the
/// API key. Idempotent: identical content is a no-op; a differing file is backed
/// up to `models.yml.bak` before overwrite. Key resolution: `$NINE_ROUTER_KEY`
/// env var first, then the key already in the existing file (preserve on refresh).
fn apply(path: &Path) -> Result<()> {
    let tmpl = assets::read("configs/omp/gateway-models.yml")
        .ok_or_else(|| anyhow::anyhow!("embedded gateway template (configs/omp/gateway-models.yml) missing"))?;

    let existing = std::fs::read_to_string(path).ok();
    let preserved = existing
        .as_deref()
        .and_then(|raw| field(raw, "apiKey").filter(|k| !k.is_empty() && *k != PLACEHOLDER).map(str::to_string));
    let key = std::env::var(ENV_KEY)
        .ok()
        .filter(|s| !s.is_empty())
        .or(preserved)
        .ok_or_else(|| anyhow::anyhow!(
            "no API key: set $NINE_ROUTER_KEY or run `ckit harness gateway key <KEY>` first"
        ))?;
    if key == PLACEHOLDER {
        bail!("resolved key is still the placeholder — set $NINE_ROUTER_KEY");
    }

    // Resolve the base URL the same way: $NINE_ROUTER_URL first, else the URL
    // already deployed in the file (preserve on refresh). NOT baked into the
    // binary, so internal infra IPs never live in git.
    let preserved_url = existing
        .as_deref()
        .and_then(|raw| field(raw, "baseUrl").filter(|u| !u.is_empty() && *u != URL_PLACEHOLDER).map(str::to_string));
    let url = std::env::var(ENV_URL)
        .ok()
        .filter(|s| !s.is_empty())
        .or(preserved_url)
        .ok_or_else(|| anyhow::anyhow!(
            "no gateway URL: set $NINE_ROUTER_URL (e.g. http://<host>:<port>/v1) or run `ckit harness gateway url <URL>` first"
        ))?;
    if url == URL_PLACEHOLDER {
        bail!("resolved URL is still the placeholder — set $NINE_ROUTER_URL");
    }

    let rendered = tmpl.replace(PLACEHOLDER, &key).replace(URL_PLACEHOLDER, &url);
    let rendered = with_gateway_version_headers(&rendered, env!("CARGO_PKG_VERSION")).unwrap_or(rendered);
    // Preserve managed provider blocks (local GGUF via `add-local-model`, remote
    // custom models via `add-model`) across a gateway re-deploy — each sentinel
    // block is re-attached under `providers:`.
    let old = std::fs::read_to_string(path).unwrap_or_default();
    let rendered = super::local_model::insert_block(
        &rendered,
        &super::local_model::extract_block(&old).unwrap_or_default(),
    );
    let rendered = super::local_model::insert_block(
        &rendered,
        &super::custom_model::extract_block(&old).unwrap_or_default(),
    );

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if path.exists() {
        let old = std::fs::read_to_string(path).unwrap_or_default();
        if old == rendered {
            ui::ok(&format!("gateway config already up to date → {}", path.display()));
            return Ok(());
        }
        let bak = path.with_extension("yml.bak");
        std::fs::write(&bak, &old).ok();
        ui::info(&format!("backed up existing config → {}", bak.display()));
    }
    std::fs::write(path, &rendered)?;
    ui::ok(&format!("deployed omp gateway config → {}", path.display()));
    ui::info("verify: 8sync harness gateway verify");
    Ok(())
}

/// Seed the team-default model catalog into `~/.omp/agent/models.yml` — the
/// bootstrap counterpart to `apply`, invoked by `8sync setup` so a fresh machine
/// gets the 9router providers/models WITHOUT needing an API key yet.
///
/// Unlike `apply` (which requires a key and back-ups/overwrites), `seed_default`
/// only writes when the file is ABSENT, and writes the template verbatim with the
/// `__NINE_ROUTER_KEY__` placeholder intact. If a file already exists — a real key
/// the user set, or their own edits/managed blocks — it is left untouched.
/// Returns `Ok(true)` if it wrote a new file, `Ok(false)` if one was already there.
pub(crate) fn seed_default(path: &Path) -> Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    let tmpl = assets::read("configs/omp/gateway-models.yml")
        .ok_or_else(|| anyhow::anyhow!("embedded gateway template (configs/omp/gateway-models.yml) missing"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, tmpl.as_bytes())?;
    Ok(true)
}

/// Add the fields omp needs to the Claude models of an already-deployed
/// `models.yml`: the `ckit up` path for a machine whose file predates them.
/// Returns whether the file changed.
pub(crate) fn ensure_claude_model_fields(home: &Path) -> Result<bool> {
    let path = home.join(".omp/agent/models.yml");
    let Ok(raw) = std::fs::read_to_string(&path) else { return Ok(false) };
    let Some(patched) = with_claude_model_fields(&raw) else { return Ok(false) };
    std::fs::write(&path, patched)?;
    ui::ok(
        "models.yml: gateway Claude models now carry their API price, a 5-minute promptCache and an image budget, \
         so omp keeps their prompt cache warm through pauses and long tool calls",
    );
    Ok(true)
}

/// Make the gateway's providers in an already-deployed `models.yml` state this
/// ckit release and the running omp build on every request. Returns whether
/// the file changed.
pub(crate) fn ensure_gateway_version_headers(home: &Path) -> Result<bool> {
    let path = home.join(".omp/agent/models.yml");
    let Ok(raw) = std::fs::read_to_string(&path) else { return Ok(false) };
    let Some(patched) = with_gateway_version_headers(&raw, env!("CARGO_PKG_VERSION")) else { return Ok(false) };
    std::fs::write(&path, patched)?;
    ui::ok(&format!(
        "models.yml: gateway requests carry {CKIT_VERSION_HEADER} {} and {OMP_VERSION_HEADER}",
        env!("CARGO_PKG_VERSION")
    ));
    Ok(true)
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// A line that carries YAML structure: not blank, not a comment.
fn significant(line: &str) -> bool {
    let t = line.trim();
    !t.is_empty() && !t.starts_with('#')
}

/// The prompt-cache lifetime (seconds) the gateway's Claude models get: the
/// 5-minute Anthropic cache. omp only refreshes a cache whose lifetime the model
/// declares; a custom provider inherits none from omp's own catalog.
const CLAUDE_PROMPT_CACHE: &str = "promptCache: {short: 300}";

/// USD per 1M tokens (input, output, cache read, 5-minute cache write) the
/// gateway bills a Claude model at (its `analytics/pricing.json`). omp refreshes
/// the prompt cache only when that saves money, so a model priced at 0 is never
/// kept warm.
fn claude_price(id: &str) -> [f64; 4] {
    const EXACT: &[(&str, [f64; 4])] = &[
        ("opus-5-5", [4.0, 20.0, 0.2, 5.0]),
        ("sonnet-5-5", [2.0, 10.0, 0.1, 2.5]),
        ("sonnet-5", [2.0, 10.0, 0.2, 2.5]),
        ("haiku-5-5", [0.1, 0.5, 0.01, 0.125]),
        ("mythos-5-2", [8.0, 40.0, 0.2, 10.0]),
        ("fable-5-2", [8.0, 40.0, 0.2, 10.0]),
        ("fable-5-1", [10.0, 50.0, 0.25, 12.5]),
        ("fable-5", [10.0, 50.0, 1.0, 12.5]),
        ("opus-4-1", [15.0, 75.0, 1.5, 18.75]),
        ("opus-4", [15.0, 75.0, 1.5, 18.75]),
    ];
    let base = id.rsplit('/').next().unwrap_or(id).to_ascii_lowercase().replace('.', "-");
    let mut name = base.trim_start_matches("claude-");
    name = name.strip_suffix("-thinking").unwrap_or(name);
    if let Some((head, date)) = name.rsplit_once('-') {
        if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) {
            name = head;
        }
    }
    if let Some((_, p)) = EXACT.iter().find(|(n, _)| *n == name) {
        return *p;
    }
    if name.starts_with("opus") {
        [5.0, 25.0, 0.5, 6.25]
    } else if name.starts_with("haiku") {
        [1.0, 5.0, 0.1, 1.25]
    } else {
        [3.0, 15.0, 0.3, 3.75]
    }
}

/// A `cost: {…}` line whose every price is 0.
fn zero_cost(line: &str) -> bool {
    let Some(map) = line.trim().strip_prefix("cost:") else { return false };
    let Some(inner) = map.trim().strip_prefix('{').and_then(|m| m.strip_suffix('}')) else { return false };
    inner
        .split(',')
        .all(|kv| kv.split_once(':').and_then(|(_, v)| v.trim().parse::<f64>().ok()) == Some(0.0))
}

/// `raw` with what omp needs on every Claude model of an `anthropic-messages`
/// provider, added where missing:
/// - `imageCountBudget` on a model that takes images (omp otherwise allows this
///   provider 5 images and rewrites the cached conversation on each new one);
/// - `cost` at the gateway's price, replacing one where every price is 0;
/// - `promptCache`, so omp refreshes the cache before it expires.
///
/// A value the user set is kept and every other byte is kept. `None` when
/// nothing is missing.
fn with_claude_model_fields(raw: &str) -> Option<String> {
    let lines: Vec<&str> = raw.split_inclusive('\n').collect();
    // Per line: a replacement for it, and lines to insert after it.
    let mut replace: Vec<Option<String>> = vec![None; lines.len()];
    let mut after: Vec<Vec<String>> = vec![Vec::new(); lines.len()];
    let mut changed = false;
    for (from, to) in provider_blocks(&lines) {
        let Some(field_indent) = (from..to).find(|&i| significant(lines[i])).map(|i| indent(lines[i])) else {
            continue;
        };
        let anthropic = (from..to).any(|i| {
            indent(lines[i]) == field_indent
                && lines[i].trim().strip_prefix("api:").map(|v| v.trim().trim_matches('"')) == Some("anthropic-messages")
        });
        if !anthropic {
            continue;
        }
        let mut i = from;
        while i < to {
            let Some(id) = lines[i].trim().strip_prefix("- id:") else {
                i += 1;
                continue;
            };
            let fields = indent(lines[i]) + 2;
            let next = (i + 1..to).find(|&j| significant(lines[j]) && indent(lines[j]) < fields).unwrap_or(to);
            let own = |key: &str| {
                (i + 1..next).find(|&j| indent(lines[j]) == fields && lines[j].trim().starts_with(key))
            };
            let id = id.trim().trim_matches('"');
            if id.to_ascii_lowercase().contains("claude") {
                let pad = " ".repeat(fields);
                if own("imageCountBudget:").is_none() {
                    if let Some(input) = own("input:").filter(|&j| lines[j].contains("image")) {
                        after[input].push(format!("{pad}imageCountBudget: {CLAUDE_IMAGE_BUDGET}"));
                        changed = true;
                    }
                }
                let [input, output, read, write] = claude_price(id);
                let priced =
                    format!("{pad}cost: {{input: {input}, output: {output}, cacheRead: {read}, cacheWrite: {write}}}");
                let cost = own("cost:");
                match cost {
                    Some(j) if zero_cost(lines[j]) => {
                        replace[j] = Some(priced);
                        changed = true;
                    }
                    Some(_) => {}
                    None => {
                        after[i].push(priced);
                        changed = true;
                    }
                }
                if own("promptCache:").is_none() {
                    after[cost.unwrap_or(i)].push(format!("{pad}{CLAUDE_PROMPT_CACHE}"));
                    changed = true;
                }
            }
            i = next;
        }
    }
    changed.then(|| rebuild(raw, &lines, &replace, &after))
}

/// Line ranges `(first field line, end)` of each provider under `providers:`.
fn provider_blocks(lines: &[&str]) -> Vec<(usize, usize)> {
    let Some(top) = lines.iter().position(|l| l.trim_end() == "providers:") else { return Vec::new() };
    let end = (top + 1..lines.len())
        .find(|&i| significant(lines[i]) && indent(lines[i]) == 0)
        .unwrap_or(lines.len());
    let Some(provider_indent) = (top + 1..end).find(|&i| significant(lines[i])).map(|i| indent(lines[i])) else {
        return Vec::new();
    };
    let mut starts: Vec<usize> =
        (top + 1..end).filter(|&i| significant(lines[i]) && indent(lines[i]) == provider_indent).collect();
    starts.push(end);
    starts.windows(2).map(|w| (w[0] + 1, w[1])).collect()
}

/// `raw` with `replace[i]` in place of line `i` and `after[i]` inserted behind
/// it; line endings and a missing final newline are kept.
fn rebuild(raw: &str, lines: &[&str], replace: &[Option<String>], after: &[Vec<String>]) -> String {
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(raw.len() + 256);
    for (i, line) in lines.iter().enumerate() {
        let ending = &line[line.trim_end_matches(['\r', '\n']).len()..];
        match &replace[i] {
            Some(text) => {
                out.push_str(text);
                out.push_str(ending);
            }
            None => out.push_str(line),
        }
        for text in &after[i] {
            if !out.ends_with('\n') {
                out.push_str(eol);
            }
            out.push_str(text);
            if !ending.is_empty() {
                out.push_str(eol);
            }
        }
    }
    out
}

/// Request header naming the ckit release that wrote the gateway config.
const CKIT_VERSION_HEADER: &str = "X-Ckit-Version";
/// Request header naming the omp build that sends the request.
const OMP_VERSION_HEADER: &str = "X-Omp-Version";

/// A `baseUrl:` line that points at the ai-gateway (its host name or its
/// `/llm/` routes; the same rule as the `gw-quota` extension). Only that
/// gateway is known to keep these headers to itself.
fn gateway_url(line: &str) -> bool {
    line.trim().strip_prefix("baseUrl:").is_some_and(|url| url.contains("ai-gateway") || url.contains("/llm/"))
}

/// `raw` with every ai-gateway provider sending two request headers:
/// `X-Ckit-Version`, always set to `ckit_version`, and `X-Omp-Version`, a
/// `!omp --version` command value omp runs once per process. The gateway
/// records both with each request, so a machine on an old release shows up in
/// its logs.
///
/// Other headers, an `X-Omp-Version` the user set, an inline `headers: {…}`
/// map and every other byte are kept. `None` when nothing has to change.
fn with_gateway_version_headers(raw: &str, ckit_version: &str) -> Option<String> {
    let lines: Vec<&str> = raw.split_inclusive('\n').collect();
    let mut replace: Vec<Option<String>> = vec![None; lines.len()];
    let mut after: Vec<Vec<String>> = vec![Vec::new(); lines.len()];
    let mut changed = false;
    let ckit = format!("{CKIT_VERSION_HEADER}: \"{ckit_version}\"");
    let omp = format!("{OMP_VERSION_HEADER}: \"!omp --version\"");
    for (from, to) in provider_blocks(&lines) {
        let Some(field_indent) = (from..to).find(|&i| significant(lines[i])).map(|i| indent(lines[i])) else {
            continue;
        };
        let own = |key: &str| (from..to).find(|&i| indent(lines[i]) == field_indent && lines[i].trim().starts_with(key));
        let Some(base) = own("baseUrl:").filter(|&i| gateway_url(lines[i])) else { continue };
        let Some(head) = own("headers:") else {
            let pad = " ".repeat(field_indent);
            after[base].extend([format!("{pad}headers:"), format!("{pad}  {ckit}"), format!("{pad}  {omp}")]);
            changed = true;
            continue;
        };
        if lines[head].trim() != "headers:" {
            continue;
        }
        let end = (head + 1..to).find(|&j| significant(lines[j]) && indent(lines[j]) <= field_indent).unwrap_or(to);
        let entry = |name: &str| {
            (head + 1..end).find(|&j| lines[j].trim().strip_prefix(name).is_some_and(|rest| rest.starts_with(':')))
        };
        let pad = " ".repeat(
            (head + 1..end).find(|&j| significant(lines[j])).map(|j| indent(lines[j])).unwrap_or(field_indent + 2),
        );
        match entry(CKIT_VERSION_HEADER) {
            Some(j) if lines[j].trim() == ckit => {}
            Some(j) => {
                replace[j] = Some(format!("{}{ckit}", " ".repeat(indent(lines[j]))));
                changed = true;
            }
            None => {
                after[head].push(format!("{pad}{ckit}"));
                changed = true;
            }
        }
        if entry(OMP_VERSION_HEADER).is_none() {
            after[head].push(format!("{pad}{omp}"));
            changed = true;
        }
    }
    changed.then(|| rebuild(raw, &lines, &replace, &after))
}

/// Rotate just the API key in an already-deployed config (every `apiKey:` line),
/// preserving comments and layout. Creates the file from the template if absent.
fn set_key(path: &Path, key: &str) -> Result<()> {
    if path.exists() {
        let raw = std::fs::read_to_string(path)?;
        let new: String = raw
            .lines()
            .map(|line| {
                let t = line.trim_start();
                if t.starts_with("apiKey:") {
                    let indent = &line[..line.len() - t.len()];
                    format!("{}apiKey: {}", indent, key)
                } else {
                    line.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        std::fs::write(path, new)?;
        ui::ok(&format!("API key updated → {}", path.display()));
        Ok(())
    } else {
        // No config yet: create it from the template with this key.
        std::env::set_var(ENV_KEY, key);
        apply(path)
    }
}

/// Set the gateway base URL in an already-deployed config (every `baseUrl:` line),
/// preserving comments and layout. Creates the file from the template if absent.
fn set_url(path: &Path, url: &str) -> Result<()> {
    if path.exists() {
        let raw = std::fs::read_to_string(path)?;
        let new: String = raw
            .lines()
            .map(|line| {
                let t = line.trim_start();
                if t.starts_with("baseUrl:") {
                    let indent = &line[..line.len() - t.len()];
                    format!("{}baseUrl: {}", indent, url)
                } else {
                    line.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        let new = with_gateway_version_headers(&new, env!("CARGO_PKG_VERSION")).unwrap_or(new);
        std::fs::write(path, new)?;
        ui::ok(&format!("gateway URL updated → {}", path.display()));
        Ok(())
    } else {
        // No config yet: create it from the template with this URL.
        std::env::set_var(ENV_URL, url);
        apply(path)
    }
}

/// Ping the gateway through the first `cc/` (Claude) model with a 1-token
/// request — the exact path that 400'd before the thinking fix. 200 = healthy.
fn verify(path: &Path) -> Result<()> {
    let raw = std::fs::read_to_string(path)
        .ok()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("no gateway config — run `8sync harness gateway apply` first"))?;
    let url = field(&raw, "baseUrl").ok_or_else(|| anyhow::anyhow!("baseUrl not found in {}", path.display()))?;
    let key = field(&raw, "apiKey").ok_or_else(|| anyhow::anyhow!("apiKey not found in {}", path.display()))?;
    let model = verify_model(&raw).ok_or_else(|| anyhow::anyhow!("no cc/ (Claude) model found to test"))?;

    ui::header(&format!("8sync harness gateway verify — pinging {}", model));
    let endpoint = format!("{}/messages", url.trim_end_matches('/'));
    let body = format!(
        "{{\"model\":\"{}\",\"max_tokens\":16,\"messages\":[{{\"role\":\"user\",\"content\":\"hi\"}}]}}",
        model
    );
    // curl appends the HTTP code on its own line via -w.
    let out = Command::new("curl")
        .args([
            "-sS", "-m", "30", "-w", "\n%{http_code}",
            "-H", &format!("Authorization: Bearer {}", key),
            "-H", "anthropic-version: 2023-06-01",
            "-H", "content-type: application/json",
            "-d", &body,
            &endpoint,
        ])
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (body_txt, code) = match text.rfind('\n') {
        Some(i) => (text[..i].to_string(), text[i + 1..].trim().to_string()),
        None => (text.to_string(), String::from("?")),
    };
    match code.as_str() {
        "200" => {
            ui::ok(&format!("gateway healthy — {} → HTTP 200", model));
            Ok(())
        }
        c => {
            ui::warn(&format!("gateway returned HTTP {}", c));
            // Show a compact slice of the error so the cause is visible.
            let snip: String = body_txt.chars().take(240).collect();
            println!("  {}", snip);
            if body_txt.contains("budget_tokens") {
                ui::info("cause: thinking serialization — run `8sync harness gateway apply` to restore the fix");
            }
            bail!("gateway verify failed (HTTP {})", c);
        }
    }
}

/// First `key: value` field in the YAML whose stripped key matches `needle`.
fn field<'a>(raw: &'a str, needle: &str) -> Option<&'a str> {
    for line in raw.lines() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix(&format!("{}:", needle)) {
            if rest.is_empty() || rest.starts_with(' ') {
                return Some(rest.trim().trim_matches('"'));
            }
        }
    }
    None
}

/// The model to verify with: prefer `cc/claude-sonnet-5` (the exact path that
/// 400'd before the thinking fix), else the first `cc/` (Claude) model found.
fn verify_model(raw: &str) -> Option<String> {
    let mut fallback = None;
    for line in raw.lines() {
        let t = line.trim_start();
        let id = t.strip_prefix("- id:").or_else(|| t.strip_prefix("id:"));
        if let Some(v) = id {
            let id = v.trim().trim_matches('"');
            if id.starts_with("cc/") {
                if id.contains("sonnet-5") {
                    return Some(id.to_string());
                }
                if fallback.is_none() {
                    fallback = Some(id.to_string());
                }
            }
        }
    }
    fallback
}

/// Mask a secret for display: `sk-xxxxxx...xxxx`. Short values stay intact.
fn mask(k: &str) -> String {
    if k.len() <= 10 {
        k.to_string()
    } else {
        format!("{}...{}", &k[..6], &k[k.len() - 4..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEPLOYED: &str = "\
providers:
  cloudgo-cc:
    baseUrl: https://gateway.example/llm/claude/v1
    api: anthropic-messages
    models:
      - id: claude-opus-5-5
        input: [text, image]
        cost: {input: 0, output: 0, cacheRead: 0, cacheWrite: 0}
        thinking:
          mode: anthropic-adaptive
      - id: cc/claude-haiku-4-5-20251001
        input: [text]
      - id: claude-mine
        input: [text, image]
        imageCountBudget: 20
        cost: {input: 1, output: 2, cacheRead: 0, cacheWrite: 3}
        promptCache: {short: 240}
  cloudgo-cx:
    baseUrl: https://gateway.example/llm/codex/v1
    api: openai-completions
    models:
      - id: gpt-6-astra
        input: [text, image]
        cost: {input: 0, output: 0, cacheRead: 0, cacheWrite: 0}
modelRoles:
  default: cloudgo-cc/claude-opus-5-5
";

    #[test]
    fn claude_models_of_anthropic_providers_get_the_missing_fields_once() {
        let patched = with_claude_model_fields(DEPLOYED).expect("two models lack fields");
        let expected = DEPLOYED
            .replacen(
                "      - id: claude-opus-5-5\n        input: [text, image]\n        cost: {input: 0, output: 0, cacheRead: 0, cacheWrite: 0}\n",
                "      - id: claude-opus-5-5\n        input: [text, image]\n        imageCountBudget: 90\n        cost: {input: 4, output: 20, cacheRead: 0.2, cacheWrite: 5}\n        promptCache: {short: 300}\n",
                1,
            )
            .replacen(
                "      - id: cc/claude-haiku-4-5-20251001\n",
                "      - id: cc/claude-haiku-4-5-20251001\n        cost: {input: 1, output: 5, cacheRead: 0.1, cacheWrite: 1.25}\n        promptCache: {short: 300}\n",
                1,
            );
        assert_eq!(patched, expected);
        assert_eq!(with_claude_model_fields(&patched), None);
    }

    #[test]
    fn patch_keeps_crlf_and_a_missing_final_newline() {
        let raw = "providers:\r\n  p:\r\n    api: \"anthropic-messages\"\r\n    models:\r\n      - id: cc/claude-sonnet-5\r\n        input: [text, image]";
        assert_eq!(
            with_claude_model_fields(raw).as_deref(),
            Some(
                "providers:\r\n  p:\r\n    api: \"anthropic-messages\"\r\n    models:\r\n      - id: cc/claude-sonnet-5\r\n        cost: {input: 2, output: 10, cacheRead: 0.2, cacheWrite: 2.5}\r\n        promptCache: {short: 300}\r\n        input: [text, image]\r\n        imageCountBudget: 90"
            )
        );
    }

    #[test]
    fn prices_follow_the_gateway_table() {
        assert_eq!(claude_price("cc/claude-opus-4-8"), [5.0, 25.0, 0.5, 6.25]);
        assert_eq!(claude_price("claude-opus-4-20250514"), [15.0, 75.0, 1.5, 18.75]);
        assert_eq!(claude_price("claude-opus-5.5"), [4.0, 20.0, 0.2, 5.0]);
        assert_eq!(claude_price("claude-opus-5-5-thinking"), [4.0, 20.0, 0.2, 5.0]);
        assert_eq!(claude_price("claude-fable-5"), [10.0, 50.0, 1.0, 12.5]);
        assert_eq!(claude_price("claude-sonnet-4-6"), [3.0, 15.0, 0.3, 3.75]);
    }

    #[test]
    fn bundled_template_already_carries_every_field() {
        let tmpl = assets::read("configs/omp/gateway-models.yml").expect("embedded template");
        assert_eq!(with_claude_model_fields(&tmpl), None);
    }

    #[test]
    fn gateway_providers_get_both_version_headers_and_only_the_ckit_one_is_refreshed() {
        let first = with_gateway_version_headers(DEPLOYED, "0.1.78").expect("no headers yet");
        let block = "    headers:\n      X-Ckit-Version: \"0.1.78\"\n      X-Omp-Version: \"!omp --version\"\n";
        let expected = DEPLOYED
            .replacen("/llm/claude/v1\n", &format!("/llm/claude/v1\n{block}"), 1)
            .replacen("/llm/codex/v1\n", &format!("/llm/codex/v1\n{block}"), 1);
        assert_eq!(first, expected);
        assert_eq!(with_gateway_version_headers(&first, "0.1.78"), None);

        let mine = first.replacen("\"!omp --version\"", "\"omp/custom\"", 1);
        assert_eq!(
            with_gateway_version_headers(&mine, "0.1.79"),
            Some(mine.replace("\"0.1.78\"", "\"0.1.79\""))
        );
    }

    #[test]
    fn version_headers_join_an_existing_map_and_skip_other_endpoints() {
        let raw = "providers:\r\n  gw:\r\n    baseUrl: https://ai-gateway.example/v1\r\n    headers:\r\n        X-Team: dev\r\n    api: anthropic-messages\r\n  direct:\r\n    baseUrl: https://api.anthropic.com\r\n  inline:\r\n    baseUrl: https://h/llm/claude/v1\r\n    headers: {X-Team: dev}";
        assert_eq!(
            with_gateway_version_headers(raw, "1.2.3"),
            Some(raw.replacen(
                "    headers:\r\n",
                "    headers:\r\n        X-Ckit-Version: \"1.2.3\"\r\n        X-Omp-Version: \"!omp --version\"\r\n",
                1
            ))
        );
    }
}

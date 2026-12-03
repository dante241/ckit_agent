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

/// Add the image budget to an already-deployed `models.yml`: the `ckit up` path
/// for a machine whose file predates it. Returns whether the file changed.
pub(crate) fn ensure_image_budget(home: &Path) -> Result<bool> {
    let path = home.join(".omp/agent/models.yml");
    let Ok(raw) = std::fs::read_to_string(&path) else { return Ok(false) };
    let Some(patched) = with_image_budget(&raw) else { return Ok(false) };
    std::fs::write(&path, patched)?;
    ui::ok(&format!(
        "models.yml: Claude models now keep {} images per request (omp default 5 rewrote the prompt cache on every new image)",
        CLAUDE_IMAGE_BUDGET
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

/// `raw` with `imageCountBudget` added to every Claude model of an
/// `anthropic-messages` provider that takes images and sets no budget of its
/// own. `None` when nothing is missing. Every other byte is kept.
fn with_image_budget(raw: &str) -> Option<String> {
    let lines: Vec<&str> = raw.split_inclusive('\n').collect();
    let top = lines.iter().position(|l| l.trim_end() == "providers:")?;
    let end = (top + 1..lines.len())
        .find(|&i| significant(lines[i]) && indent(lines[i]) == 0)
        .unwrap_or(lines.len());
    let provider_indent = (top + 1..end).find(|&i| significant(lines[i])).map(|i| indent(lines[i]))?;
    let mut starts: Vec<usize> =
        (top + 1..end).filter(|&i| significant(lines[i]) && indent(lines[i]) == provider_indent).collect();
    starts.push(end);

    // (line to insert after, indent of the model's fields)
    let mut inserts: Vec<(usize, usize)> = Vec::new();
    for w in starts.windows(2) {
        let (from, to) = (w[0] + 1, w[1]);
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
            if id.to_ascii_lowercase().contains("claude") && own("imageCountBudget:").is_none() {
                if let Some(input) = own("input:").filter(|&j| lines[j].contains("image")) {
                    inserts.push((input, fields));
                }
            }
            i = next;
        }
    }
    if inserts.is_empty() {
        return None;
    }

    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(raw.len() + inserts.len() * 40);
    let mut pending = inserts.iter().peekable();
    for (i, line) in lines.iter().enumerate() {
        out.push_str(line);
        if let Some(&&(_, fields)) = pending.peek().filter(|(at, _)| *at == i) {
            pending.next();
            if !line.ends_with('\n') {
                out.push_str(eol);
            }
            out.push_str(&format!("{}imageCountBudget: {}", " ".repeat(fields), CLAUDE_IMAGE_BUDGET));
            if line.ends_with('\n') {
                out.push_str(eol);
            }
        }
    }
    Some(out)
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
        thinking:
          mode: anthropic-adaptive
      - id: claude-text-only
        input: [text]
      - id: claude-mine
        input: [text, image]
        imageCountBudget: 20
  cloudgo-cx:
    baseUrl: https://gateway.example/llm/codex/v1
    api: openai-completions
    models:
      - id: gpt-6-astra
        input: [text, image]
modelRoles:
  default: cloudgo-cc/claude-opus-5-5
";

    #[test]
    fn budget_goes_to_claude_image_models_only_and_only_once() {
        let patched = with_image_budget(DEPLOYED).expect("one model lacks the budget");
        let expected = DEPLOYED.replacen(
            "      - id: claude-opus-5-5\n        input: [text, image]\n",
            "      - id: claude-opus-5-5\n        input: [text, image]\n        imageCountBudget: 90\n",
            1,
        );
        assert_eq!(patched, expected);
        assert_eq!(with_image_budget(&patched), None);
    }

    #[test]
    fn budget_keeps_crlf_and_a_missing_final_newline() {
        let raw = "providers:\r\n  p:\r\n    api: \"anthropic-messages\"\r\n    models:\r\n      - id: cc/claude-sonnet-5\r\n        input: [text, image]";
        assert_eq!(
            with_image_budget(raw).as_deref(),
            Some(format!("{raw}\r\n        imageCountBudget: 90").as_str())
        );
    }

    #[test]
    fn bundled_template_already_carries_the_budget() {
        let tmpl = assets::read("configs/omp/gateway-models.yml").expect("embedded template");
        assert!(tmpl.contains("imageCountBudget: 90"));
        assert_eq!(with_image_budget(&tmpl), None);
    }
}

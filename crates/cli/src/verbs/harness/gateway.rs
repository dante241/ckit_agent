//! `ckit harness gateway` — the team ai-gateway as an omp vendor.
//!
//! The `cloudgo-gateway` omp extension registers the gateway's providers
//! (`cloudgo-cc` Claude, `cloudgo-cx` Codex). Their models, prices and thinking
//! settings come from the gateway's `/models`, and the key lives in omp's
//! credential store (`/login` → CloudGO Gateway). This module deploys that
//! extension with the gateway URL and this ckit's version written in, stores a
//! key through `omp auth import`, and moves a machine off the hand-written
//! `models.yml` providers the extension replaces.
//!
//! The gateway URL is not part of the ckit sources: it comes from
//! `$CKIT_GATEWAY_URL`, `ckit harness gateway url <URL>`, the deployed
//! extension, or the old `cloudgo-cc` provider in `models.yml`.
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{assets, env_detect, ui};

const EXT_ASSET: &str = "extensions/cloudgo-gateway.ts";
const EXT_REL: &str = ".omp/agent/extensions/cloudgo-gateway.ts";
/// Earlier ckit's prompt-cache extension; the gateway extension now sets that rule.
const RETIRED_PREWARM_REL: &str = ".omp/agent/extensions/gw-prewarm.ts";
const URL_PLACEHOLDER: &str = "__CKIT_GATEWAY_URL__";
const VERSION_PLACEHOLDER: &str = "__CKIT_VERSION__";
/// Env var naming the gateway root (e.g. `https://<host>/llm`).
const ENV_URL: &str = "CKIT_GATEWAY_URL";
/// The providers the extension registers. One key serves both.
const PROVIDERS: [&str; 2] = ["cloudgo-cc", "cloudgo-cx"];
/// Route the Claude provider's base URL adds to the gateway root.
const CLAUDE_PATH: &str = "/claude/v1";

pub(crate) fn harness_gateway(env: &env_detect::Env, args: &[String]) -> Result<()> {
    let arg = |i: usize| args.get(i).map(|s| s.trim()).filter(|s| !s.is_empty());
    match args.first().map(String::as_str) {
        Some("url") => match arg(1) {
            Some(u) => set_url(&env.home, u),
            None => {
                ui::warn("usage: ckit harness gateway url <URL>   (the gateway root, e.g. https://<host>/llm)");
                Ok(())
            }
        },
        Some("key") => match arg(1) {
            Some(k) => {
                import_key(k)?;
                ui::ok(&format!("gateway key stored for {} (omp credential store)", PROVIDERS.join(" + ")));
                Ok(())
            }
            None => {
                ui::warn("usage: ckit harness gateway key <KEY>   (or in omp: /login → CloudGO Gateway)");
                Ok(())
            }
        },
        Some("verify") => verify(&env.home),
        Some("status") | None => status(&env.home),
        Some(other) => {
            ui::warn(&format!("unknown gateway subcommand: {}", other));
            ui::info("try: ckit harness gateway status | url <URL> | key <KEY> | verify");
            Ok(())
        }
    }
}

/// `ckit up` / setup: deploy the extension when a gateway URL is known, then
/// move the old `models.yml` providers' key into omp's credential store and
/// drop those providers. Without a URL nothing changes.
pub(crate) fn ensure_gateway(home: &Path) -> Result<()> {
    let models = home.join(".omp/agent/models.yml");
    // `None`: a file we could not read (non-UTF-8, root-owned) is never rewritten or deleted.
    let raw = match std::fs::read_to_string(&models) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(String::new()),
        Err(e) => {
            ui::warn(&format!("{} not readable ({e}); left as-is", models.display()));
            None
        }
    };
    if let Some(raw) = raw.as_deref().filter(|r| models.exists() && !super::local_model::has_providers(r)) {
        // An earlier migration left it empty; omp will not start on that.
        super::local_model::write_models_yml(&models, raw)?;
    }
    let raw = raw.unwrap_or_default();
    let legacy = if raw.is_empty() { None } else { split_legacy(&raw) };
    let url = env_url()
        .or_else(|| deployed_url(home))
        .or_else(|| legacy.as_ref().and_then(|l| l.url.clone()));
    let Some(url) = url else { return Ok(()) };
    deploy_extension(home, &url)?;
    let Some(legacy) = legacy else { return Ok(()) };
    if legacy.keys_differ {
        ui::warn("cloudgo-cc and cloudgo-cx in models.yml use different keys; not moved — log in with `/login` → CloudGO Gateway, then remove both blocks");
        return Ok(());
    }
    let Some(key) = legacy.key.as_deref().filter(|k| literal_key(k)) else {
        ui::warn("models.yml still defines the gateway providers; log in with `/login` → CloudGO Gateway, then remove them");
        return Ok(());
    };
    if let Err(e) = import_key(key) {
        ui::warn(&format!("gateway key not moved into omp ({e:#}); models.yml left as-is"));
        return Ok(());
    }
    std::fs::write(models.with_extension("yml.bak"), &raw)?;
    super::local_model::write_models_yml(&models, &legacy.rest)?;
    ui::ok(&format!(
        "{} now come from the cloudgo-gateway extension; key moved into omp's credential store, \
         provider blocks removed from models.yml (backup: models.yml.bak)",
        PROVIDERS.join(" + ")
    ));
    Ok(())
}

/// Whether the extension is deployed with a gateway URL.
pub(crate) fn configured(home: &Path) -> bool {
    deployed_url(home).is_some()
}

/// `$CKIT_GATEWAY_URL`, normalised like `gateway url`; an invalid one is ignored.
fn env_url() -> Option<String> {
    let u = std::env::var(ENV_URL).ok()?;
    match normalize_url(u.trim()) {
        Ok(u) => Some(u),
        Err(e) => {
            ui::warn(&format!("${ENV_URL} ignored: {e:#}"));
            None
        }
    }
}

/// The gateway root: `http(s)://…`, no trailing `/`, no Claude route.
fn normalize_url(url: &str) -> Result<String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        bail!("gateway URL must start with https:// or http:// (got {url})");
    }
    let url = url.trim_end_matches('/');
    Ok(url.strip_suffix(CLAUDE_PATH).unwrap_or(url).to_string())
}

fn ext_path(home: &Path) -> PathBuf {
    home.join(EXT_REL)
}

/// `-e <cloudgo-gateway.ts>` for an omp run started with `--no-extensions`:
/// without it the gateway providers (`cloudgo-cc` / `cloudgo-cx`) do not exist
/// in that run, so neither does its model.
pub(crate) fn extension_args() -> Vec<std::ffi::OsString> {
    dirs::home_dir()
        .map(|h| ext_path(&h))
        .filter(|p| p.exists())
        .map(|p| vec!["-e".into(), p.into_os_string()])
        .unwrap_or_default()
}

/// The gateway URL written into the deployed extension.
fn deployed_url(home: &Path) -> Option<String> {
    let body = std::fs::read_to_string(ext_path(home)).ok()?;
    let line = body.lines().find(|l| l.starts_with("const GATEWAY = "))?;
    let url = line.split('"').nth(1)?;
    (url != URL_PLACEHOLDER && !url.is_empty()).then(|| url.to_string())
}

/// Write the extension with `url` and this ckit's version; drop the retired
/// prompt-cache extension it supersedes.
fn deploy_extension(home: &Path, url: &str) -> Result<()> {
    let tmpl = assets::read(EXT_ASSET).ok_or_else(|| anyhow!("embedded {EXT_ASSET} missing"))?;
    let body = tmpl
        .replace(URL_PLACEHOLDER, url.trim_end_matches('/'))
        .replace(VERSION_PLACEHOLDER, env!("CARGO_PKG_VERSION"));
    let path = ext_path(home);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(body.as_str()) {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(&path, body)?;
        ui::ok(&format!("cloudgo-gateway extension → {}", path.display()));
    }
    if std::fs::remove_file(home.join(RETIRED_PREWARM_REL)).is_ok() {
        ui::ok("removed gw-prewarm extension (the cloudgo-gateway extension sets its prompt-cache rule)");
    }
    Ok(())
}

fn set_url(home: &Path, url: &str) -> Result<()> {
    deploy_extension(home, &normalize_url(url)?)?;
    ui::info("restart omp, then log in: /login → CloudGO Gateway   (or: ckit harness gateway key <KEY>)");
    Ok(())
}

/// Store `key` as the login of every gateway provider (`omp auth import`).
fn import_key(key: &str) -> Result<()> {
    let doc = json!({
        "version": 1,
        "credentials": PROVIDERS.iter().map(|p| json!({
            "provider": p,
            "credential": {"type": "api_key", "key": key, "source": "login"},
        })).collect::<Vec<_>>(),
    });
    let mut child = Command::new("omp")
        .args(["auth", "import", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("omp not found")?;
    child.stdin.take().expect("piped stdin").write_all(doc.to_string().as_bytes())?;
    let out = child.wait_with_output()?;
    if !out.status.success() {
        bail!("omp auth import failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

/// Models omp currently offers per gateway provider (`omp models --json`).
fn model_counts() -> Result<[usize; 2]> {
    let out = Command::new("omp").args(["models", "--json"]).output().context("omp not found")?;
    let v: Value = serde_json::from_slice(&out.stdout).context("omp models --json: unexpected output")?;
    let mut counts = [0; 2];
    for m in v["models"].as_array().into_iter().flatten() {
        if let Some(i) = PROVIDERS.iter().position(|p| m["provider"] == *p) {
            counts[i] += 1;
        }
    }
    Ok(counts)
}

fn status(home: &Path) -> Result<()> {
    ui::header("ckit harness gateway — the team ai-gateway in omp");
    let Some(url) = deployed_url(home) else {
        ui::warn("no gateway URL yet — omp has no CloudGO Gateway vendor");
        ui::info("run: ckit harness gateway url <URL>   (the URL you were given)");
        return Ok(());
    };
    println!("  url       : {url}");
    println!("  extension : {}", ext_path(home).display());
    match model_counts() {
        Ok(c) => {
            for (p, n) in PROVIDERS.iter().zip(c) {
                println!("  {p:<10}: {n} model(s)");
            }
            if c == [0, 0] {
                ui::info("no models: log in with /login → CloudGO Gateway (or ckit harness gateway key <KEY>)");
            }
        }
        Err(e) => ui::warn(&format!("{e:#}")),
    }
    Ok(())
}

/// The gateway answers `/models` for this machine's key: omp lists its models.
fn verify(home: &Path) -> Result<()> {
    if !configured(home) {
        bail!("no gateway URL — run `ckit harness gateway url <URL>` first");
    }
    let counts = model_counts()?;
    if counts == [0, 0] {
        bail!("omp lists no gateway model — log in (/login → CloudGO Gateway) or check the key");
    }
    ui::ok(&format!("gateway OK — cloudgo-cc {} model(s), cloudgo-cx {} model(s)", counts[0], counts[1]));
    Ok(())
}

/// A key written literally, not an omp env-var name (any case), `$VAR` or `!command`.
/// Gateway keys contain `-`, env-var names never do.
fn literal_key(k: &str) -> bool {
    !k.is_empty() && !k.starts_with(['!', '$']) && !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// A line that carries YAML structure: not blank, not a comment.
fn significant(line: &str) -> bool {
    let t = line.trim();
    !t.is_empty() && !t.starts_with('#')
}

/// The gateway providers of an old `models.yml`, split off the rest.
#[derive(Debug, PartialEq)]
struct Legacy {
    /// Gateway root taken from the `cloudgo-cc` base URL.
    url: Option<String>,
    key: Option<String>,
    /// The two providers carry different keys: one login cannot replace both.
    keys_differ: bool,
    /// The file without those providers (and without an emptied `providers:`).
    rest: String,
}

fn split_legacy(raw: &str) -> Option<Legacy> {
    let lines: Vec<&str> = raw.split_inclusive('\n').collect();
    let start = lines.iter().position(|l| l.trim_end() == "providers:")?;
    let end = (start + 1..lines.len()).find(|&i| significant(lines[i]) && indent(lines[i]) == 0).unwrap_or(lines.len());
    let child = (start + 1..end).find(|&i| significant(lines[i])).map(|i| indent(lines[i]))?;
    let headers: Vec<usize> = (start + 1..end).filter(|&i| significant(lines[i]) && indent(lines[i]) == child).collect();
    let mut drop = vec![false; lines.len()];
    let (mut url, mut key, mut keys_differ) = (None, None::<String>, false);
    for (n, &h) in headers.iter().enumerate() {
        let name = lines[h].trim().trim_end_matches(':');
        if !PROVIDERS.contains(&name) {
            continue;
        }
        for i in h..headers.get(n + 1).copied().unwrap_or(end) {
            drop[i] = true;
            let t = lines[i].trim();
            let value = |k: &str| t.strip_prefix(k).map(scalar);
            if let Some(v) = value("baseUrl:").filter(|_| name == PROVIDERS[0]) {
                url = v.trim_end_matches('/').strip_suffix(CLAUDE_PATH).map(str::to_string);
            }
            if let Some(v) = value("apiKey:") {
                match &key {
                    None => key = Some(v),
                    Some(k) => keys_differ |= *k != v,
                }
            }
        }
    }
    if !drop.contains(&true) {
        return None;
    }
    if !(start + 1..end).any(|i| !drop[i] && significant(lines[i])) {
        drop[start..end].fill(true);
    }
    let rest = lines.iter().zip(&drop).filter(|(_, d)| !**d).map(|(l, _)| *l).collect();
    Some(Legacy { url, key, keys_differ, rest })
}

/// A plain YAML scalar value: an ` #` comment dropped, then one pair of quotes.
fn scalar(v: &str) -> String {
    let v = v.split(" #").next().unwrap_or(v).trim();
    let unquoted = ['"', '\''].iter().find_map(|q| v.strip_prefix(*q).and_then(|s| s.strip_suffix(*q)));
    unquoted.unwrap_or(v).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "\
providers:
  cloudgo-cc:
    baseUrl: https://gw.example/llm/claude/v1
    apiKey: sk-team-1
    api: anthropic-messages
    models:
      - id: claude-opus-5-5

  local-gguf:
    baseUrl: http://127.0.0.1:8080/v1
    api: openai-completions
  cloudgo-cx:
    baseUrl: https://gw.example/llm/codex/v1
    apiKey: sk-team-1
    api: openai-responses
modelRoles:
  default: cloudgo-cc/claude-opus-5-5
";

    #[test]
    fn gateway_providers_are_split_off_and_the_rest_is_kept() {
        let l = split_legacy(OLD).expect("gateway providers present");
        assert_eq!(l.url.as_deref(), Some("https://gw.example/llm"));
        assert_eq!(l.key.as_deref(), Some("sk-team-1"));
        assert_eq!(
            l.rest,
            "providers:\n  local-gguf:\n    baseUrl: http://127.0.0.1:8080/v1\n    api: openai-completions\n\
             modelRoles:\n  default: cloudgo-cc/claude-opus-5-5\n"
        );
    }

    #[test]
    fn an_emptied_providers_map_goes_too() {
        let raw = "providers:\n  cloudgo-cc:\n    baseUrl: https://gw.example/llm/claude/v1\n    apiKey: k-1\n";
        assert_eq!(split_legacy(raw).unwrap().rest, "");
        assert_eq!(split_legacy("providers:\n  other:\n    baseUrl: x\n"), None);
    }

    #[test]
    fn only_literal_keys_are_moved() {
        assert!(literal_key("sk-abc123"));
        assert!(!literal_key("NINE_ROUTER_KEY"));
        assert!(!literal_key("gw_key"));
        assert!(!literal_key("$GW_KEY"));
        assert!(!literal_key("!pass show gw"));
    }

    #[test]
    fn quoted_or_commented_keys_are_read_as_written_and_differing_keys_block_the_move() {
        let one = |v: &str| split_legacy(&format!("providers:\n  cloudgo-cc:\n    apiKey: {v}\n")).unwrap().key;
        assert_eq!(one("'sk-abc'").as_deref(), Some("sk-abc"));
        assert_eq!(one("\"sk-abc\"").as_deref(), Some("sk-abc"));
        assert_eq!(one("sk-abc  # team key").as_deref(), Some("sk-abc"));
        let two = |cc: &str, cx: &str| {
            split_legacy(&format!("providers:\n  cloudgo-cx:\n    apiKey: {cx}\n  cloudgo-cc:\n    apiKey: {cc}\n")).unwrap().keys_differ
        };
        assert!(two("sk-CC", "sk-CX"));
        assert!(!two("sk-1", "'sk-1'"));
    }

    #[test]
    fn deployed_extension_carries_url_and_version() {
        let home = std::env::temp_dir().join(format!("ckit-gw-{}", std::process::id()));
        deploy_extension(&home, "https://gw.example/llm/").unwrap();
        let body = std::fs::read_to_string(ext_path(&home)).unwrap();
        assert!(body.contains("const GATEWAY = \"https://gw.example/llm\";"));
        assert!(body.contains(&format!("const CKIT_VERSION = \"{}\";", env!("CARGO_PKG_VERSION"))));
        assert_eq!(deployed_url(&home).as_deref(), Some("https://gw.example/llm"));
        std::fs::remove_dir_all(&home).unwrap();
    }
}

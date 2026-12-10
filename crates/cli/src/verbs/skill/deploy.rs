//! Bundled-skill deployment (embedded assets → ~/.omp/skills) and codegraph
//! bootstrap. The building blocks `ckit harness init` composes.
use anyhow::Result;
use std::path::Path;
use std::process::Command;

use crate::{assets, env_detect, ui};

/// Every bundled skill: (asset prefix, deployed dir under `~/.omp/skills/`).
/// Always-on first (read order), then on-demand specialists. Encore/full-flow
/// are on-demand + tech-gated. Global-only: never copied into a project.
pub(crate) const BUNDLED: [(&str, &str); 18] = [
    ("skills/codegraph",               "codegraph"),
    ("skills/karpathy",                "karpathy-guidelines"),
    ("skills/ponytail",                "ponytail"),
    ("skills/assp-skill",              "assp-skill"),
    ("skills/impeccable",              "impeccable"),
    ("skills/taste-skill",             "taste-skill"),
    ("skills/ckit-cli",               "ckit-cli"),
    ("skills/image-routing",           "image-routing"),
    ("skills/locate-anything",         "locate-anything"),
    ("skills/code-review-and-quality", "code-review-and-quality"),
    ("skills/senior-security",         "senior-security"),
    ("skills/senior-frontend",         "senior-frontend"),
    ("skills/full-flow",               "full-flow"),
    ("skills/encore-deploy",           "encore-deploy"),
    ("skills/last30days",              "last30days"),
    ("skills/token-bench",             "token-bench"),
    ("skills/feature",                 "feature"),
    ("skills/ui-fidelity",             "ui-fidelity"),
];

/// Deployed dir name for builtin asset `skills/<asset>` (e.g. `karpathy` →
/// `karpathy-guidelines`); opt-in builtins outside `BUNDLED` keep their name.
pub(crate) fn bundled_target(asset: &str) -> &str {
    BUNDLED
        .iter()
        .find(|(prefix, _)| prefix.strip_prefix("skills/") == Some(asset))
        .map_or(asset, |(_, name)| name)
}

/// Deploy every bundled skill tree under `assets/skills/<name>/` into
/// `~/.omp/skills/<name>/`. Each tree is deployed verbatim including any
/// `references/` or `scripts/` subdirs. Shell scripts get mode 0755.
pub(crate) fn install_bundled_global(env: &env_detect::Env) -> Result<()> {
    let skills_dir = env.home.join(".omp/skills");
    for (asset_prefix, name) in BUNDLED {
        let target_dir = skills_dir.join(name);
        std::fs::create_dir_all(&target_dir)?;
        let (written, _unchanged) = assets::install_tree(asset_prefix, &target_dir)?;
        if written > 0 {
            ui::ok(&format!("synced {} ({} file(s) written) → {}", name, written, target_dir.display()));
        }
        // Older builds deployed under the asset name (`karpathy` beside
        // `karpathy-guidelines`); that copy is never refreshed, so drop it.
        let asset = asset_prefix.trim_start_matches("skills/");
        let stale = skills_dir.join(asset);
        if asset != name
            && std::fs::read_to_string(stale.join("SKILL.md"))
                .is_ok_and(|s| s.lines().any(|l| l.trim() == format!("name: {}", name)))
        {
            std::fs::remove_dir_all(&stale)?;
            ui::ok(&format!("removed stale duplicate {} (served as {})", stale.display(), name));
        }
    }
    // Older builds wrote a master force-load file here; APPEND_SYSTEM.md replaced
    // it and nothing reads it anymore. Drop it only while it is still ckit's own.
    let orphan = skills_dir.join("00-force-load.md");
    if std::fs::read_to_string(&orphan).is_ok_and(|s| s.starts_with("# 00 — Force Load Skills (managed by")) {
        std::fs::remove_file(&orphan)?;
        ui::ok(&format!("removed retired {}", orphan.display()));
    }
    Ok(())
}

/// Commands, extensions and bundled skills are global-only: a project copy
/// shadows the global one and never gets refreshed, so take it out of the way.
/// `.omp` is usually untracked, so the copy is moved to `.omp/removed/` rather
/// than deleted — any local edit stays recoverable.
fn remove_project_copy(root: &Path, rel: &str) {
    let path = root.join(rel);
    if !path.exists() {
        return;
    }
    let backup = root.join(".omp/removed").join(rel.trim_start_matches(".omp/"));
    let _ = std::fs::remove_dir_all(&backup);
    let _ = std::fs::remove_file(&backup);
    if let Some(p) = backup.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    if std::fs::rename(&path, &backup).is_ok() {
        ui::ok(&format!("moved project copy {} → {} (served globally)", rel, backup.display()));
    }
}

/// Move the project's copies of bundled skills out of `.omp/skills/`. Run it
/// before injecting AGENTS.md so the force-load list never names a moved skill.
pub(crate) fn remove_project_skill_copies(root: &Path) {
    for (_, name) in BUNDLED {
        remove_project_copy(root, &format!(".omp/skills/{}", name));
    }
}

/// Clean cutover for machines that installed an earlier ckit: remove retired
/// artifacts. `/gs` command + skill (superseded by `/auto`), the legacy `cook`
/// *skill* (superseded by the `/cook` *command*) and the `8sync-cli` skill
/// (renamed `ckit-cli`). Idempotent no-op when absent.
pub(crate) fn cleanup_legacy_gs(home: &Path, root: Option<&Path>) {
    let _ = std::fs::remove_file(home.join(".omp/agent/commands/gs.md"));
    let _ = std::fs::remove_dir_all(home.join(".omp/skills/gs"));
    let _ = std::fs::remove_dir_all(home.join(".omp/skills/cook"));
    let _ = std::fs::remove_dir_all(home.join(".omp/skills/8sync-cli"));
    rename_registry_entry(&crate::brand::config_dir(home).join("skills.toml"));
    if let Some(r) = root {
        let _ = std::fs::remove_file(r.join(".omp/commands/gs.md"));
        let _ = std::fs::remove_dir_all(r.join(".omp/skills/gs"));
        let _ = std::fs::remove_dir_all(r.join("su-code/skills/gs")); // pre-rename legacy location
        let _ = std::fs::remove_dir_all(r.join(".omp/skills/cook")); // superseded by /cook command
        let _ = std::fs::remove_dir_all(r.join(".omp/skills/8sync-cli"));
        rename_registry_entry(&r.join("agents/skills.toml"));
    }
}

/// Point a skills.toml entry for the old `8sync-cli` skill at `ckit-cli`.
fn rename_registry_entry(path: &Path) {
    let Ok(body) = std::fs::read_to_string(path) else { return };
    if body.contains("8sync-cli") {
        let _ = std::fs::write(path, body.replace("8sync-cli", "ckit-cli"));
    }
}

/// Ensure a skill directory follows the Agent Skills 3-folder layout:
///   <name>/ ├── SKILL.md  ├── scripts/  └── references/
/// Idempotent. Empty dirs are intentional.
pub(crate) fn ensure_skill_layout(dir: &Path) {
    for sub in ["scripts", "references"] {
        let p = dir.join(sub);
        if !p.exists() {
            let _ = std::fs::create_dir_all(&p);
        }
    }
}

/// Recursively copy `src` into `dst`. Skips `.git/` (vendor copies should not
/// carry the git history of an unrelated repo). Overwrites existing files.
pub(crate) fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".git" { continue; }
        let from = entry.path();
        let to = dst.join(&name);
        let ft = entry.file_type()?;
        if ft.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if ft.is_symlink() {
            // Resolve and copy the target as a regular file (keeps vendor copy self-contained).
            if let Ok(target) = std::fs::read_link(&from) {
                let resolved = if target.is_absolute() { target } else { from.parent().map(|p| p.join(&target)).unwrap_or(target) };
                if resolved.is_file() {
                    std::fs::copy(&resolved, &to)?;
                }
            }
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Make sure the `codegraph` binary is installed (upstream curl installer) and
/// registered in the skills.toml registry. The SKILL.md tree is deployed
/// separately from embedded assets.
pub(crate) fn ensure_codegraph(env: &env_detect::Env) -> Result<()> {
    if which::which("codegraph").is_err() {
        ui::step("codegraph (binary missing — running upstream installer)");
        // Windows has no POSIX `sh` for the curl|sh bundle installer; codegraph
        // ships on npm (`@colbymchenry/codegraph`), so install it via bun/npm.
        if crate::platform::os() == crate::platform::Os::Windows {
            match install_node_pkg("codegraph", "@colbymchenry/codegraph") {
                Ok(()) => ui::ok("codegraph installed"),
                Err(e) => ui::warn(&format!("{} — skill SKILL.md was still deployed", e)),
            }
        } else {
            let url = "https://raw.githubusercontent.com/colbymchenry/codegraph/main/install.sh";
            let st = Command::new("sh")
                .arg("-c")
                .arg(format!("curl -fsSL {} | sh", url))
                .status();
            match st {
                Ok(s) if s.success() => ui::ok("codegraph installed"),
                Ok(s) => ui::warn(&format!("codegraph installer exited {} — skill SKILL.md was still deployed", s)),
                Err(e) => ui::warn(&format!("could not run installer: {} — continuing", e)),
            }
        }
    } else {
        let v = env_detect::cmd_version("codegraph", &["--version"]).unwrap_or_default();
        ui::skip("codegraph", &format!("present ({})", v));
    }

    let toml_path = crate::brand::config_dir(&env.home).join("skills.toml");
    if let Some(parent) = toml_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let existing = std::fs::read_to_string(&toml_path).unwrap_or_default();
    if !existing.contains("[codegraph]") {
        let mut s = existing;
        if !s.ends_with('\n') && !s.is_empty() {
            s.push('\n');
        }
        s.push_str("\n[codegraph]\nsrc  = \"builtin:codegraph\"\nwhen = \"always\"\n");
        std::fs::write(&toml_path, s)?;
        ui::ok(&format!("registered 'codegraph' → {}", toml_path.display()));
    }
    Ok(())
}

/// Register CodeGraph's local MCP server with omp. The same `codegraph` binary
/// serves MCP over stdio with `codegraph serve --mcp`; project indexes still live
/// per-repo in `.codegraph/` and are initialized by `ensure_codegraph_init`.
pub(crate) fn ensure_codegraph_mcp(env: &env_detect::Env) -> Result<()> {
    if which::which("codegraph").is_err() {
        ui::warn("codegraph binary not on PATH — skipping codegraph MCP registration");
        return deregister_omp_mcp(&env.home, "codegraph");
    }
    register_codegraph_mcp(&env.home)
}

/// The server stays mounted for its file watcher (the CLI verbs never re-sync the
/// index), with its own instructions left out of the prompt: they send every
/// lookup to `explore`, against the cheapest-verb routing in APPEND_SYSTEM.
fn register_codegraph_mcp(home: &Path) -> Result<()> {
    let plain = stdio_entry("codegraph", &["serve", "--mcp"], &[]);
    let mut entry = plain.clone();
    entry["instructions"] = serde_json::Value::Bool(false);
    register_omp_mcp(home, "codegraph", entry, &[plain])
}

/// If `<root>/.codegraph/` is missing and the `codegraph` binary is on PATH,
/// run `codegraph init <root>`. Best-effort: warns on failure, never bails.
pub(crate) fn ensure_codegraph_init(root: &Path) {
    let marker = root.join(".codegraph");
    if marker.exists() {
        ui::skip(&marker.display().to_string(), "codegraph already initialised");
        return;
    }
    if which::which("codegraph").is_err() {
        ui::warn("codegraph binary not on PATH — skipping `codegraph init`");
        return;
    }
    ui::step(&format!("codegraph init {}", root.display()));
    let st = Command::new("codegraph").arg("init").arg(root).status();
    match st {
        Ok(s) if s.success() => ui::ok(&format!("initialised {}", marker.display())),
        Ok(s) => ui::warn(&format!("`codegraph init` exited {} — run manually", s)),
        Err(e) => ui::warn(&format!("could not invoke codegraph: {}", e)),
    }
}

/// True if `name` is listed under `disabledServers` in the user's `mcp.json`.
/// The durable "I removed this MCP" opt-out: `ckit harness` HONORS it — it will
/// not reinstall or re-register a server the user turned off, and it deregisters
/// any lingering `mcpServers` entry. Remove the name from `disabledServers` to let
/// harness manage the server again.
pub(crate) fn mcp_opted_out(home: &Path, name: &str) -> bool {
    std::fs::read_to_string(home.join(".omp/agent/mcp.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| {
            v.get("disabledServers")
                .and_then(|d| d.as_array())
                .map(|a| a.iter().any(|x| x.as_str() == Some(name)))
        })
        .unwrap_or(false)
}

/// MCP servers `harness` registers only on request (`ckit harness mcp <name> on`).
pub(crate) const OPTIONAL_MCPS: [&str; 2] = ["codebase-memory-mcp", "serena"];

/// Optional servers the user switched on: `enabled = [...]` in `~/.config/ckit/mcp.toml`.
fn mcp_optins(home: &Path) -> Vec<String> {
    std::fs::read_to_string(crate::brand::config_dir(home).join("mcp.toml"))
        .ok()
        .and_then(|s| toml::from_str::<toml::Table>(&s).ok())
        .and_then(|t| {
            t.get("enabled")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        })
        .unwrap_or_default()
}

/// True if the user switched the optional MCP server `name` on. `disabledServers`
/// (`mcp_opted_out`) still wins over it.
pub(crate) fn mcp_opted_in(home: &Path, name: &str) -> bool {
    mcp_optins(home).iter().any(|n| n == name)
}

/// Record that the optional MCP server `name` is switched on or off.
pub(crate) fn set_mcp_opted_in(home: &Path, name: &str, on: bool) -> Result<()> {
    let mut names = mcp_optins(home);
    names.retain(|n| n != name);
    if on {
        names.push(name.to_string());
    }
    names.sort();
    let mut doc = toml::Table::new();
    doc.insert("enabled".into(), toml::Value::Array(names.into_iter().map(toml::Value::String).collect()));
    let dir = crate::brand::config_dir(home);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("mcp.toml"), toml::to_string(&doc)?)?;
    Ok(())
}

/// Ensure the `codebase-memory-mcp` binary is installed (upstream installer,
/// binary-only): `harness web` reads its graph through the CLI. The omp MCP
/// server is off by default; it is registered only once the user switched it on,
/// and an entry ckit wrote earlier is removed otherwise.
pub(crate) fn ensure_codebase_memory_mcp(env: &env_detect::Env) -> Result<()> {
    // User opt-out: `codebase-memory-mcp` in `disabledServers` means "removed".
    // Honor it so harness never reinstalls/re-registers it behind the user's back.
    if mcp_opted_out(&env.home, "codebase-memory-mcp") {
        ui::skip("codebase-memory-mcp", "in disabledServers — left removed (not reinstalled/registered)");
        return deregister_omp_mcp(&env.home, "codebase-memory-mcp");
    }
    if which::which("codebase-memory-mcp").is_err() {
        ui::step("codebase-memory-mcp (binary missing — upstream installer, binary-only)");
        // The upstream installer is a POSIX `curl | bash` script; Windows has no
        // `sh`, so skip it there rather than shelling out to a missing tool.
        if crate::platform::os() == crate::platform::Os::Windows {
            ui::warn("codebase-memory-mcp has no Windows installer yet — skipping MCP registration");
            return deregister_omp_mcp(&env.home, "codebase-memory-mcp");
        }
        let url = "https://raw.githubusercontent.com/DeusData/codebase-memory-mcp/main/install.sh";
        let st = Command::new("sh")
            .arg("-c")
            .arg(format!("curl -fsSL {} | bash -s -- --skip-config", url))
            .status();
        match st {
            Ok(s) if s.success() => ui::ok("codebase-memory-mcp installed"),
            Ok(s) => ui::warn(&format!("codebase-memory-mcp installer exited {} — continuing", s)),
            Err(e) => ui::warn(&format!("could not run installer: {} — continuing", e)),
        }
    } else {
        let v = env_detect::cmd_version("codebase-memory-mcp", &["--version"]).unwrap_or_default();
        ui::skip("codebase-memory-mcp", &format!("present ({})", v));
    }
    if !mcp_opted_in(&env.home, "codebase-memory-mcp") {
        ui::skip("codebase-memory-mcp MCP", "off by default — `ckit harness mcp codebase-memory-mcp on` registers it");
        return retire_default_mcp(&env.home, "codebase-memory-mcp", &[stdio_entry("codebase-memory-mcp", &[], &[])]);
    }
    // Only register when the binary actually resolved — otherwise omp would get
    // a broken MCP entry pointing at a missing command. Purge any stale entry.
    if which::which("codebase-memory-mcp").is_err() {
        ui::warn("codebase-memory-mcp not on PATH — skipping MCP registration");
        return deregister_omp_mcp(&env.home, "codebase-memory-mcp");
    }
    // Self-index on every MCP connect — no manual reindex needed thereafter.
    let _ = Command::new("codebase-memory-mcp")
        .args(["config", "set", "auto_index", "true"])
        .status();
    register_omp_mcp(&env.home, "codebase-memory-mcp", stdio_entry("codebase-memory-mcp", &[], &[]), &[])
}

/// Load omp's `mcp.json` for an in-place edit: missing file → `{}`. A file that
/// exists but is not a JSON object (hand edit with a comment / trailing comma)
/// is an error — rewriting it would wipe every server the user configured.
pub(crate) fn load_omp_mcp(path: &Path) -> std::result::Result<serde_json::Value, String> {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(serde_json::json!({})),
        Err(e) => return Err(format!("{}: {}", path.display(), e)),
    };
    match serde_json::from_str::<serde_json::Value>(&raw) {
        Ok(v) if v.is_object() => Ok(v),
        Ok(_) => Err(format!("{} is not a JSON object — fix it by hand, left untouched", path.display())),
        Err(e) => Err(format!("{} does not parse ({}) — fix it by hand, left untouched", path.display(), e)),
    }
}

/// Add an MCP server `name` (entry `desired`) to omp's user MCP config
/// (`~/.omp/agent/mcp.json`), preserving any servers already there. An existing
/// entry is replaced only when it is exactly one of the `legacy` entries ckit wrote
/// earlier (old file saved as `mcp.json.bak`); any other entry is the user's and is kept.
fn register_omp_mcp(home: &Path, name: &str, desired: serde_json::Value, legacy: &[serde_json::Value]) -> Result<()> {
    let mcp_path = home.join(".omp/agent/mcp.json");
    if let Some(p) = mcp_path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut root = match load_omp_mcp(&mcp_path) {
        Ok(v) => v,
        Err(e) => {
            ui::warn(&format!("cannot register {} MCP: {}", name, e));
            return Ok(());
        }
    };
    let obj = root.as_object_mut().unwrap();
    obj.entry("$schema").or_insert_with(|| {
        serde_json::Value::String(
            "https://raw.githubusercontent.com/can1357/oh-my-pi/main/packages/coding-agent/src/config/mcp-schema.json"
                .to_string(),
        )
    });
    let servers = obj.entry("mcpServers").or_insert_with(|| serde_json::json!({}));
    if !servers.is_object() {
        *servers = serde_json::json!({});
    }
    let smap = servers.as_object_mut().unwrap();
    if let Some(cur) = smap.get(name) {
        if cur == &desired {
            ui::skip(name, "already in omp mcp.json");
            return Ok(());
        }
        let ckit_written = legacy.contains(cur);
        if !ckit_written {
            ui::skip(name, "customized in omp mcp.json — kept");
            return Ok(());
        }
        std::fs::copy(&mcp_path, mcp_path.with_extension("json.bak"))?;
        smap.insert(name.to_string(), desired);
        std::fs::write(&mcp_path, serde_json::to_string_pretty(&root)?)?;
        ui::ok(&format!("updated {} MCP → {} (old file: mcp.json.bak)", name, mcp_path.display()));
        return Ok(());
    }
    smap.insert(name.to_string(), desired);
    std::fs::write(&mcp_path, serde_json::to_string_pretty(&root)?)?;
    ui::ok(&format!("registered {} MCP → {}", name, mcp_path.display()));
    Ok(())
}

/// The `mcp.json` entry ckit writes for a stdio server.
fn stdio_entry(command: &str, args: &[&str], env: &[(&str, &str)]) -> serde_json::Value {
    let mut entry = serde_json::json!({ "type": "stdio", "command": command, "args": args });
    // Only emit an `env` key when there are vars — keeps the stored entry for the
    // env-less servers byte-identical (so the equality self-heal check holds).
    if !env.is_empty() {
        let env_obj: serde_json::Map<String, serde_json::Value> = env
            .iter()
            .map(|(k, v)| (k.to_string(), serde_json::Value::String(v.to_string())))
            .collect();
        entry
            .as_object_mut()
            .expect("stdio mcp server is an object")
            .insert("env".into(), serde_json::Value::Object(env_obj));
    }
    entry
}

/// Remove the entry of an optional MCP server the user has not switched on, when
/// it is one of the `written` entries ckit registered (old file saved as
/// `mcp.json.bak`). Any other entry is the user's own and is kept.
fn retire_default_mcp(home: &Path, name: &str, written: &[serde_json::Value]) -> Result<()> {
    let mcp_path = home.join(".omp/agent/mcp.json");
    let Ok(mut root) = load_omp_mcp(&mcp_path) else {
        return Ok(());
    };
    let Some(smap) = root.get_mut("mcpServers").and_then(|v| v.as_object_mut()) else {
        return Ok(());
    };
    match smap.get(name) {
        None => return Ok(()),
        Some(cur) if !written.contains(cur) => {
            ui::skip(name, "customized in omp mcp.json — kept");
            return Ok(());
        }
        Some(_) => {}
    }
    std::fs::copy(&mcp_path, mcp_path.with_extension("json.bak"))?;
    smap.remove(name);
    std::fs::write(&mcp_path, serde_json::to_string_pretty(&root)?)?;
    ui::warn(&format!(
        "removed `{name}` from omp mcp.json — off by default (old file: mcp.json.bak); `ckit harness mcp {name} on` registers it again"
    ));
    Ok(())
}

/// Best-effort bootstrap of `uv` (Astral's Python tool manager) — the canonical
/// runner for serena (`uvx`). User-level curl
/// install (no sudo); lands in `~/.local/bin` (already on PATH). Idempotent.
/// Returns true if `uv` is available afterwards.
fn ensure_uv() -> bool {
    if which::which("uv").is_ok() {
        return true;
    }
    ui::step("uv (missing — bootstrapping Astral uv: powers serena)");
    if crate::platform::os() == crate::platform::Os::Windows {
        // No POSIX `sh` on Windows — use uv's PowerShell installer instead.
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-Command", "irm https://astral.sh/uv/install.ps1 | iex"])
            .status();
    } else {
        let _ = Command::new("sh")
            .arg("-c")
            .arg("curl -fsSL https://astral.sh/uv/install.sh | sh")
            .status();
    }
    which::which("uv").is_ok()
}

/// Install an npm-distributed CLI on Windows, where the upstream `curl | sh`
/// installers don't run. Prefers `bun` (how omp itself self-updates), falls
/// back to `npm`, else errors with an actionable hint. Resolves the tool via
/// `which` because `std::process::Command` on Windows won't find `npm.cmd`
/// from the bare name `npm`.
pub(crate) fn install_node_pkg(bin: &str, pkg_name: &str) -> Result<()> {
    if let Ok(bun) = which::which("bun") {
        let st = Command::new(bun).args(["add", "-g", pkg_name]).status()?;
        if !st.success() {
            anyhow::bail!("`bun add -g {pkg_name}` failed");
        }
    } else if let Ok(npm) = which::which("npm") {
        let st = Command::new(npm).args(["install", "-g", pkg_name]).status()?;
        if !st.success() {
            anyhow::bail!("`npm install -g {pkg_name}` failed");
        }
    } else {
        anyhow::bail!(
            "cannot install {bin} ({pkg_name}): no `bun` or `npm` on PATH. \
             Install Bun (https://bun.sh) or Node.js, then re-run."
        );
    }
    Ok(())
}

/// Remove a stale MCP server from omp's `mcp.json` (e.g. a tool whose binary
/// failed to install) so omp never fails at startup spawning a missing
/// executable. No-op when absent or the file is unreadable.
fn deregister_omp_mcp(home: &Path, name: &str) -> Result<()> {
    let mcp_path = home.join(".omp/agent/mcp.json");
    let Ok(s) = std::fs::read_to_string(&mcp_path) else {
        return Ok(());
    };
    let Ok(mut root) = serde_json::from_str::<serde_json::Value>(&s) else {
        return Ok(());
    };
    let removed = root
        .get_mut("mcpServers")
        .and_then(|v| v.as_object_mut())
        .is_some_and(|m| m.remove(name).is_some());
    if removed {
        std::fs::write(&mcp_path, serde_json::to_string_pretty(&root)?)?;
        ui::warn(&format!("removed `{}` from omp mcp.json (not installed or retired by ckit)", name));
    }
    Ok(())
}

/// Best-effort: build/refresh the codebase-memory-mcp knowledge graph for `root`.
pub(crate) fn index_codebase_memory(root: &Path) {
    if which::which("codebase-memory-mcp").is_err() {
        return;
    }
    ui::step("codebase-memory-mcp index (knowledge graph)");
    let arg = serde_json::json!({ "repo_path": root.display().to_string() }).to_string();
    let _ = Command::new("codebase-memory-mcp")
        .args(["cli", "index_repository"])
        .arg(arg)
        .status();
}

/// Enable omp's local long-term memory (Mnemopi) in the user's omp settings
/// (`~/.omp/agent/config.yml`) so the agent recalls + retains durable project
/// memory across sessions — "deep awareness that never forgets". API-only by
/// design: `llmMode: smol` reuses the configured online model and
/// `noEmbeddings: true` uses full-text recall, so there are NO local model
/// downloads (runs on any machine). Idempotent + non-clobbering: skips if
/// Mnemopi is already configured or the user authored their own `memory:` block.
/// Ensure omp's anti-forget stack in the user's settings (`~/.omp/agent/config.yml`):
/// (1) Mnemopi long-term memory (API-only — no local model), and (2) compaction
/// tuned to fire at 50% context + when idle (snapcompact strategy stays the omp
/// default), so the agent stops forgetting skills/rules/workflow past ~50%.
/// Idempotent sentinel-block; never clobbers a user-authored `memory:` block.
pub(crate) fn ensure_omp_memory_config(home: &Path) -> Result<()> {
    let cfg = home.join(".omp/agent/config.yml");
    if let Some(p) = cfg.parent() { std::fs::create_dir_all(p)?; }
    // omp rewrites/normalizes config.yml and strips comments, so detect by KEY
    // presence (not sentinel markers) and only append top-level keys when absent.
    let mut s = std::fs::read_to_string(&cfg).unwrap_or_default();
    let mut changed = false;
    let has_mnemopi = s.contains("backend: mnemopi");
    let has_memory_key = s.lines().any(|l| l.starts_with("memory:"));
    if has_mnemopi {
        ui::skip("mnemopi memory", "backend already set");
    } else if has_memory_key {
        ui::warn("config.yml has its own `memory:` — left as-is");
    } else {
        s.push_str("\nmemory:\n  backend: mnemopi\nmnemopi:\n  scoping: per-project-tagged\n  llmMode: smol\n  noEmbeddings: true\n  polyphonicRecall: true\n");
        changed = true;
        ui::ok("mnemopi memory enabled (API-only)");
    }
    if s.lines().any(|l| l.starts_with("compaction:")) {
        ui::skip("compaction@50%", "key already present (user-configured)");
    } else {
        s.push_str("\ncompaction:\n  thresholdPercent: 50\n  idleEnabled: true\n");
        changed = true;
        ui::ok("compaction@50% + idle enabled (anti-forget)");
    }
    if changed { std::fs::write(&cfg, s)?; }
    Ok(())
}

/// Seed the team-default model-role routing into `~/.omp/agent/config.yml` so a
/// fresh machine's omp knows which model to use per role (default/plan/slow/
/// task/smol/tiny/commit/memory). Roles point at the ai-gateway providers the
/// cloudgo-gateway extension registers; they resolve once the user has logged
/// in. `task` is the subagents' model: without it omp runs them on another
/// role's model. Key-presence idempotent: if the file already has a
/// `modelRoles:` block (user-configured), it is left untouched.
pub(crate) fn ensure_omp_model_roles(home: &Path) -> Result<()> {
    let cfg = home.join(".omp/agent/config.yml");
    if let Some(p) = cfg.parent() { std::fs::create_dir_all(p)?; }
    let mut s = std::fs::read_to_string(&cfg).unwrap_or_default();
    if s.lines().any(|l| l.starts_with("modelRoles:")) {
        ui::skip("modelRoles", "already set (user-configured)");
        return Ok(());
    }
    if !s.is_empty() && !s.ends_with('\n') { s.push('\n'); }
    s.push_str(
        "modelRoles:\n  \
         default: cloudgo-cc/claude-opus-5-5:medium\n  \
         plan: cloudgo-cc/claude-opus-5-5:high\n  \
         slow: cloudgo-cc/claude-opus-5-5:high\n  \
         task: cloudgo-cc/claude-opus-5-5:medium\n  \
         smol: cloudgo-cc/claude-sonnet-5-5:medium\n  \
         tiny: cloudgo-cc/claude-haiku-5-5:low\n  \
         commit: cloudgo-cc/claude-sonnet-5-5:medium\n  \
         memory: cloudgo-cc/claude-sonnet-5-5:medium\n",
    );
    std::fs::write(&cfg, s)?;
    ui::ok("modelRoles seeded (ai-gateway: opus for default/plan/slow/subagents, sonnet for smol/commit/memory, haiku for tiny)");
    Ok(())
}

/// Deploy the omp hooks into `~/.omp/agent/hooks/pre/` — the user-scope directory
/// omp discovers (`~/.omp/hooks/pre/` is NOT scanned; hooks there never ran):
/// - `<NS>-recall.ts`: injects the live STATE at every prompt and into compaction.
/// - `<NS>-code-intel.ts`: blocks the first code grep per prompt in the main session
///   until a code-intel call ran (a retry of the same call passes); definition-lookup
///   greps (`function foo\(`, `class Foo`), `read` and subagents are never blocked.
/// Removes the legacy copy from the undiscovered dir. Idempotent (byte-identical skip).
pub(crate) fn ensure_hooks(home: &Path) -> Result<()> {
    let dir = home.join(".omp/agent/hooks/pre");
    std::fs::create_dir_all(&dir)?;
    let _ = std::fs::remove_file(home.join(".omp/hooks/pre").join(crate::brand::ns_file("recall.ts")));
    for (asset, name) in [("hooks/ckit-recall.ts", "recall.ts"), ("hooks/ckit-code-intel.ts", "code-intel.ts")] {
        let Some(body) = assets::read(asset) else { continue; };
        let target = dir.join(crate::brand::ns_file(name));
        if std::fs::read(&target).ok().as_deref() == Some(body.as_bytes()) {
            ui::skip(name, "hook already deployed");
            continue;
        }
        std::fs::write(&target, body.as_bytes())?;
        ui::ok(&format!("hook → {}", target.display()));
    }
    Ok(())
}

/// Deploy the always-apply operating directives to `~/.omp/agent/APPEND_SYSTEM.md`.
/// omp appends this verbatim to EVERY system prompt (never compacts away), so the
/// code-intel-first rule + always-on skill manifest are read on every turn — the
/// fix for "skills/rules are defined but the agent ignores them past ~50% context".
/// Idempotent (byte-identical skip); appended, so omp's base prompt is preserved.
pub(crate) fn ensure_append_system(home: &Path) -> Result<()> {
    let Some(body) = assets::read("configs/omp/APPEND_SYSTEM.md") else {
        return Ok(());
    };
    let body = crate::brand::render(&body).into_owned();
    let target = home.join(".omp/agent/APPEND_SYSTEM.md");
    if let Some(p) = target.parent() {
        std::fs::create_dir_all(p)?;
    }
    if std::fs::read_to_string(&target).ok().as_deref() == Some(body.as_str()) {
        ui::skip("APPEND_SYSTEM.md", "already deployed");
        return Ok(());
    }
    std::fs::write(&target, &body)?;
    ui::ok(&format!("always-on directives → {}", target.display()));
    Ok(())
}

/// Deploy the bundled MCP `server.json` standard spec to `~/.omp/specs/` so it's
/// present on the machine by default — the on-disk ground truth every omp session
/// follows when writing/reasoning about `mcp.json`. APPEND_SYSTEM points here.
/// Idempotent (byte-identical skip).
pub(crate) fn ensure_mcp_spec(home: &Path) -> Result<()> {
    let Some(body) = assets::read("specs/mcp-server.md") else {
        return Ok(());
    };
    let body = crate::brand::render(&body).into_owned();
    let target = home.join(".omp/specs/mcp-server.md");
    if let Some(p) = target.parent() {
        std::fs::create_dir_all(p)?;
    }
    if std::fs::read_to_string(&target).ok().as_deref() == Some(body.as_str()) {
        ui::skip("mcp-server.md", "spec already deployed");
        return Ok(());
    }
    std::fs::write(&target, &body)?;
    ui::ok(&format!("MCP standard spec → {}", target.display()));
    Ok(())
}

const SERENA_ARGS: [&str; 9] = [
    "--from",
    "git+https://github.com/oraios/serena",
    "serena",
    "start-mcp-server",
    "--context",
    "claude-code",
    "--project-from-cwd",
    "--enable-web-dashboard",
    "false",
];
const SERENA_ENV: [(&str, &str); 1] = [("SERENA_USAGE_REPORTING", "false")];
/// Entries earlier ckit versions wrote; these are upgraded in place.
const SERENA_LEGACY_ARGS: [&[&str]; 3] = [
    &["--from", "git+https://github.com/oraios/serena", "serena", "start-mcp-server", "--context", "claude-code"],
    &["--from", "git+https://github.com/oraios/serena", "start-mcp-server", "--context", "claude-code"],
    &["--from", "git+https://github.com/oraios/serena", "serena-mcp-server", "--context", "ide-assistant"],
];

/// Register serena (LSP-based semantic code toolkit) as an omp MCP server once
/// the user switched it on (off by default; an entry ckit wrote earlier is
/// removed otherwise). Launched via `uvx` (always-latest, no install); bootstraps
/// `uv` if absent. Skipped (and any stale entry purged) if uv can't install or
/// `serena` is listed in `disabledServers`.
pub(crate) fn ensure_serena_mcp(env: &env_detect::Env) -> Result<()> {
    if mcp_opted_out(&env.home, "serena") {
        ui::skip("serena MCP", "in disabledServers — left removed (not registered)");
        return deregister_omp_mcp(&env.home, "serena");
    }
    if !mcp_opted_in(&env.home, "serena") {
        ui::skip("serena MCP", "off by default — `ckit harness mcp serena on` registers it");
        let mut written = vec![stdio_entry("uvx", &SERENA_ARGS, &SERENA_ENV)];
        written.extend(SERENA_LEGACY_ARGS.iter().map(|a| stdio_entry("uvx", a, &[])));
        return retire_default_mcp(&env.home, "serena", &written);
    }
    if which::which("uvx").is_err() && which::which("uv").is_err() {
        ensure_uv();
    }
    if which::which("uvx").is_ok() || which::which("uv").is_ok() {
        let legacy: Vec<_> = SERENA_LEGACY_ARGS.iter().map(|a| stdio_entry("uvx", a, &[])).collect();
        register_omp_mcp(&env.home, "serena", stdio_entry("uvx", &SERENA_ARGS, &SERENA_ENV), &legacy)
    } else {
        ui::skip("serena MCP", "needs `uv` (https://astral.sh/uv) — install failed, skipped");
        deregister_omp_mcp(&env.home, "serena")
    }
}

/// Remove MCP servers ckit no longer registers: the Z.AI vision MCP (+ its
/// bundled skill dir; images go through built-in tools) and headroom (omp
/// already spills long tool output to artifacts).
pub(crate) fn deregister_retired_mcps(home: &Path) -> Result<()> {
    let _ = std::fs::remove_dir_all(home.join(".omp/skills/zai-vision"));
    deregister_omp_mcp(home, "zai-vision")?;
    deregister_omp_mcp(home, "headroom")
}

/// Exact tool catalogs for the MCP servers `ckit harness` auto-registers.
/// Static (spawning each server just to list tools would slow every `harness`
/// run) but kept in sync with the pinned tool sets this harness installs —
/// this is what `ensure_omp_capabilities_snapshot` embeds verbatim so the
/// agent gets EXACT tool names instead of guessing/hallucinating them (the
/// codegraph-verb hallucination bug in KNOWLEDGE.md is exactly what this
/// prevents). Unknown/user-added servers get no catalog — the snapshot says so.
fn known_mcp_tool_catalog(server: &str) -> &'static [(&'static str, &'static str)] {
    match server {
        // `codegraph serve --mcp` exposes only `codegraph_explore`; query/node/callers/
        // callees/impact/status are CLI verbs (`bash`), not MCP tools.
        "codegraph" => &[
            ("codegraph_explore", "call flow across files: ~50 KB of related source + call paths; locate with CLI `codegraph query|node|callers|impact` instead"),
        ],
        "codebase-memory-mcp" => &[
            ("search_graph", "BM25 / name-pattern / semantic search over functions, classes, routes"),
            ("query_graph", "raw Cypher against the knowledge graph (complex joins, aggregations)"),
            ("trace_path", "callers/callees, data-flow with args, or cross-service (HTTP/async) trace"),
            ("get_architecture", "packages/services/deps + Leiden community clusters overview"),
            ("get_code_snippet", "read a symbol's source by qualified_name (from search_graph first)"),
            ("get_graph_schema", "node labels + edge types available to query"),
            ("search_code", "grep enriched with graph context, deduped into containing functions"),
            ("detect_changes", "diff-based impact analysis vs a base ref/branch"),
            ("index_repository", "(re)index a repo; `cross-repo-intelligence` mode links routes across repos"),
            ("index_status", "indexing progress/state for a project"),
            ("list_projects", "every project currently indexed"),
            ("delete_project", "drop a project's index"),
            ("manage_adr", "get/update/list-sections of the Architecture Decision Record"),
            ("ingest_traces", "feed runtime traces into the graph to enrich edges"),
        ],
        "serena" => &[
            ("find_symbol", "locate classes/functions/methods by name path (supports include_body)"),
            ("find_referencing_symbols", "who calls/uses a symbol — run before editing an exported symbol"),
            ("find_declaration", "declaration of a symbol via a regex-captured call-site context"),
            ("find_implementations", "implementations of an interface/abstract symbol"),
            ("get_symbols_overview", "structural summary of a file (first call when opening it)"),
            ("replace_symbol_body", "precise symbol-level rewrite (MUST have read include_body=True first)"),
            ("insert_after_symbol", "insert code right after a def/class/method"),
            ("insert_before_symbol", "insert code right before a def/class (e.g. a new import)"),
            ("rename_symbol", "project-wide rename via LSP — use instead of text search/replace"),
            ("rename_file", "move/rename a file AND rewrite every import/reference"),
            ("safe_delete_symbol", "delete only if no references remain, else lists them"),
            ("replace_content", "regex/literal replace within one file (large wildcard ranges OK)"),
            ("replace_in_files", "bulk regex/literal replace across many files (dry_run previews first)"),
            ("get_diagnostics_for_file", "LSP errors/warnings grouped by symbol"),
            ("get_current_config", "active project/tools/contexts/modes"),
            ("activate_project", "switch the active project by name or path"),
            ("list_memories", "serena's own project memory notes (topic-filterable)"),
            ("read_memory", "read one serena memory by name"),
            ("write_memory", "write/update a serena memory"),
            ("edit_memory", "regex-edit a serena memory"),
            ("rename_memory", "rename/move a serena memory"),
            ("delete_memory", "delete a serena memory (only when explicitly asked)"),
            ("onboarding", "first-run project onboarding instructions"),
        ],
        _ => &[],
    }
}

/// Capture a manifest of omp's LIVE capability surface (version + key flags +
/// registered MCP servers + installed skills) to `~/.omp/capabilities.md` so the
/// agent (and `doctor`) know what omp actually offers this session — refreshed
/// every `ckit harness` run. This is the "read omp's README on every update"
/// step: omp is a binary, so we discover its surface from `omp --help` + the
/// config dirs. Surfaces the high-value flags the harness wants maximised:
/// `--advisor`, `--thinking`, `inspect_image`, the `--smol`/`--slow`/`--plan`
/// model roles, and retain/recall (Mnemopi).
pub(crate) fn ensure_omp_capabilities_snapshot(home: &Path) -> Result<()> {
    let omp_ver = env_detect::cmd_version("omp", &["--version"]).unwrap_or_default();
    let help = Command::new("omp")
        .arg("--help")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    let has = |flag: &str| help.contains(flag);
    let flags: [(&str, bool); 5] = [
        ("--advisor (passive turn reviewer)", has("--advisor")),
        ("--thinking (reasoning effort)", has("--thinking")),
        ("inspect_image (built-in vision tool)", help.contains("inspect_image")),
        ("--smol / --slow / --plan (adaptive models)", has("--smol")),
        ("--skills (force-load discovery)", has("--skills")),
    ];
    // Parse the "Available Tools" block straight out of `omp --help` — this is
    // omp's OWN base tool set (read/bash/edit/write/grep/glob/lsp/browser/…),
    // distinct from the MCP servers below. Parsed (not hardcoded) so it tracks
    // whatever this installed omp version actually ships.
    let builtin_tools: Vec<(String, String)> = {
        let mut out = Vec::new();
        let mut in_section = false;
        for line in help.lines() {
            if line.trim_start().starts_with("Available Tools") {
                in_section = true;
                continue;
            }
            if !in_section {
                continue;
            }
            if line.trim().is_empty() || !line.starts_with("  ") {
                break;
            }
            if let Some((name, desc)) = line.trim().split_once('-') {
                out.push((name.trim().to_string(), desc.trim().to_string()));
            }
        }
        out
    };
    let mem_on = std::fs::read_to_string(home.join(".omp/agent/config.yml"))
        .unwrap_or_default()
        .contains("backend: mnemopi");
    // Mnemopi's memory tools are added to the agent's tool set dynamically when
    // `memory.backend: mnemopi` is configured — they don't show up in the
    // static `omp --help` (which reflects the tool-less default), so they're
    // pinned here instead, gated on `mem_on`.
    let memory_tools: &[(&str, &str)] = &[
        ("recall", "search long-term memory for specific facts/entries (ranked, raw)"),
        ("reflect", "synthesize an answer across many memories (open-ended questions)"),
        ("retain", "store durable facts (decisions, prefs, project context) for future sessions"),
        ("memory_edit", "update/forget/invalidate a specific stored memory by id (from recall)"),
    ];
    let mcp_names: Vec<String> = std::fs::read_to_string(home.join(".omp/agent/mcp.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| {
            v.get("mcpServers")
                .and_then(|m| m.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()))
        })
        .unwrap_or_default();
    let mut mcp_names_sorted = mcp_names.clone();
    mcp_names_sorted.sort();
    let skill_count = std::fs::read_dir(home.join(".omp/skills"))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .count()
        })
        .unwrap_or(0);
    let mut out = String::new();
    out.push_str("# omp capabilities snapshot\n\n");
    out.push_str(&format!(
        "Captured by `ckit harness`. omp version: **{}**\n\n",
        omp_ver.trim()
    ));
    out.push_str(
        "Refreshed every `ckit harness` run (omp self-updates via `omp update`). \
         This file is the GROUND TRUTH for exact tool names/params — call these, \
         never guess or invent a tool name.\n\n",
    );
    out.push_str("## Maximise these features\n\n");
    for (label, on) in flags.iter() {
        out.push_str(&format!(
            "- [{}] {} — {}\n",
            if *on { 'x' } else { ' ' },
            label,
            if *on { "available" } else { "not detected" }
        ));
    }
    out.push_str(&format!(
        "- [{}] retain/recall/reflect (Mnemopi long-term memory) — {}\n",
        if mem_on { 'x' } else { ' ' },
        if mem_on { "ON" } else { "OFF" }
    ));
    out.push_str(
        "\n## Modality routing (token discipline)\n\n\
         Read STRUCTURE as an image, PRECISE things as text. Vision models (Opus-class): \
         render a codegraph / diagram / dashboard / big PDF with `ckit shot`/`pdf-img` and \
         read the image (modality-fit — structure beats its adjacency-list text). NEVER \
         image-ify source code / exact config / line-numbered data — text is cheaper AND \
         lossless (Claude bills images per 28x28 patch, pay-per-pixel; the 10x/90% figure \
         needs a dedicated OCR encoder, not a screenshot). Text-only models read images \
         through model-native vision when available or built-in image/inspect tools. Full table: \
         `~/.omp/skills/image-routing/SKILL.md`.\n",
    );
    out.push_str("\n## omp built-in tools (from `omp --help`)\n\n");
    if builtin_tools.is_empty() {
        out.push_str("_(could not parse — run `omp --help` manually)_\n");
    } else {
        for (name, desc) in &builtin_tools {
            out.push_str(&format!("- `{}` — {}\n", name, desc));
        }
    }
    if mem_on {
        out.push_str("\n## Memory tools (Mnemopi — ON)\n\n");
        out.push_str("`recall`/`reflect` BEFORE answering about past sessions/decisions/prefs; `retain` durable facts AFTER. Never re-derive what's already retained.\n\n");
        for (name, desc) in memory_tools {
            out.push_str(&format!("- `{}` — {}\n", name, desc));
        }
    }
    out.push_str("\n## Registered MCP servers — EXACT tool catalog\n\n");
    out.push_str(&format!(
        "`{}` server(s) in `~/.omp/agent/mcp.json`. Use these BEFORE a raw code grep (STEP 0). omp exposes every MCP tool as a `bash` command named by its REGISTERED form `mcp__<server-with-underscores>_<tool>` (e.g. `mcp__codebase_memory_mcp_search_graph`, `mcp__serena_find_symbol`): `<name> --help` prints its usage, then call it with flags or `-j '<json>'`. A project can switch a server off in its own `.omp/mcp.json`, so the session's \"MCP Tool Commands\" list decides what is callable.\n\n",
        mcp_names_sorted.len()
    ));
    for name in &mcp_names_sorted {
        let tools = known_mcp_tool_catalog(name);
        out.push_str(&format!("### {}\n\n", name));
        if tools.is_empty() {
            out.push_str("_(not a pinned harness server — no static catalog; check its own docs/`--help`)_\n\n");
        } else {
            for (tool, desc) in tools {
                out.push_str(&format!("- `{}` — {}\n", tool, desc));
            }
            out.push('\n');
        }
    }
    // Local GGUF models (mistral.rs → omp providers), if any are registered.
    let reg_raw =
        std::fs::read_to_string(home.join(".config/ckit/local-models.tsv")).unwrap_or_default();
    let locals: Vec<&str> = reg_raw.lines().filter(|l| !l.trim().is_empty()).collect();
    if !locals.is_empty() {
        out.push_str("\n## Local GGUF models (mistral.rs → omp)\n\n");
        out.push_str("On-device GGUF models served by mistral.rs (Rust, memory-safe) and registered as omp providers. Use like any model: `ckit ai --model local/<name>`. Manage: `ckit harness add-local-model list|rm`.\n\n");
        for l in &locals {
            let mut it = l.splitn(3, '\t');
            let name = it.next().unwrap_or("").trim();
            let port = it.next().unwrap_or("").trim();
            if !name.is_empty() {
                out.push_str(&format!("- `local/{}` — mistral.rs on port {}\n", name, port));
            }
        }
    }
    out.push_str(&format!(
        "## Installed skills\n\n`{}` skill dir(s) in `~/.omp/skills/`.\n",
        skill_count
    ));
    let mcp_servers = mcp_names_sorted.len();
    let target = home.join(".omp/capabilities.md");
    let changed = std::fs::read_to_string(&target).ok().as_deref() != Some(out.as_str());
    std::fs::write(&target, out)?;
    if changed {
        ui::ok(&format!(
            "omp capabilities snapshot → {} ({} · {} MCP · {} skills)",
            target.display(),
            omp_ver.trim(),
            mcp_servers,
            skill_count
        ));
    } else {
        ui::skip("omp capabilities snapshot", "unchanged");
    }
    Ok(())
}
/// Best-effort: ensure the `feynman` research CLI (companion-inc/feynman) is
/// available so the 20 feynman research skills registered in agents/skills.toml
/// (deep-research, alpha-research, literature-review, …) are functional rather
/// than inert — they shell out to `feynman`/`alpha`. A failed install is
/// non-fatal (skills still list; the user can `npx @companion-ai/feynman`
/// later). Never bails the harness run.
pub(crate) fn ensure_feynman_cli() {
    if which::which("feynman").is_ok() {
        let v = env_detect::cmd_version("feynman", &["--version"]).unwrap_or_default();
        ui::skip("feynman CLI", &format!("present ({})", v));
        return;
    }
    ui::step("feynman CLI (missing — installing @companion-ai/feynman)");
    // Global install so skills resolve `feynman` directly on PATH. `npx` remains
    // the zero-install fallback, so a non-zero exit is only a soft failure.
    let cmd = "npm install -g @companion-ai/feynman 2>/dev/null || true";
    match Command::new("sh").arg("-c").arg(cmd).status() {
        Ok(s) if s.success() && which::which("feynman").is_ok() => {
            ui::ok("feynman CLI installed (research skills functional)");
        }
        _ => ui::warn(
            "feynman global install skipped/failed — skills still list (run via `npx @companion-ai/feynman`)",
        ),
    }
}

/// Deploy the `ckit-workflow` omp extension — a gsd-pi-grade surface that
/// registers model-callable workflow tools (wf_state_get/set, persisted across
/// compaction via a custom session entry) + a `/wf` status command + a
/// session_start state-restore handler. Lives in omp's global config dir
/// (`~/.omp/agent/extensions/`) so it NEVER patches omp core → omp updates stay
/// safe. With `root`, a stale project copy is removed (global-only). Exported
/// workflows (`harness web`) are separate `<root>/.omp/extensions/<name>.ts` files.
pub(crate) fn ensure_workflow_extension(home: &Path, root: Option<&Path>) -> Result<()> {
    let Some(body) = assets::read("extensions/ckit-workflow.ts") else {
        return Ok(());
    };
    let global = home.join(".omp/agent/extensions").join(crate::brand::ns_file("workflow.ts"));
    if let Some(p) = global.parent() {
        std::fs::create_dir_all(p)?;
    }
    let changed = std::fs::read_to_string(&global).map(|s| s != body).unwrap_or(true);
    std::fs::write(&global, &body)?;
    if changed {
        ui::ok(&format!("ckit-workflow extension → {}", global.display()));
    }
    if let Some(r) = root {
        remove_project_copy(r, &format!(".omp/extensions/{}", crate::brand::ns_file("workflow.ts")));
    }
    Ok(())
}

/// Deploy an omp artifact (command/extension) to the global config dir. With
/// `root`, remove the project copy at `proj_rel` (it would shadow the global one).
fn deploy_omp_pair(
    home: &Path,
    root: Option<&Path>,
    asset: &str,
    global_rel: &str,
    proj_rel: &str,
    label: &str,
) -> Result<()> {
    let Some(body) = assets::read(asset) else {
        return Ok(());
    };
    let body = if asset.ends_with(".md") { crate::brand::render(&body).into_owned() } else { body };
    let global = home.join(global_rel);
    if let Some(p) = global.parent() {
        std::fs::create_dir_all(p)?;
    }
    let changed = std::fs::read_to_string(&global).map(|s| s != body).unwrap_or(true);
    std::fs::write(&global, &body)?;
    if changed {
        ui::ok(&format!("{} → {}", label, global.display()));
    }
    if let Some(r) = root {
        remove_project_copy(r, proj_rel);
    }
    Ok(())
}

/// Deploy the gsd-pi-style automation engine — the `ckit-engine` omp extension
/// (durable slice/task state machine + code-enforced verify-retry gate + git
/// worktree tools) and its `/auto` orchestration command. 100% on omp core (config
/// dirs only, never patches omp) so updates stay safe. Mirrors the workflow ext.
pub(crate) fn ensure_engine(home: &Path, root: Option<&Path>) -> Result<()> {
    let eng = crate::brand::ns_file("engine.ts");
    deploy_omp_pair(
        home,
        root,
        "extensions/ckit-engine.ts",
        &format!(".omp/agent/extensions/{eng}"),
        &format!(".omp/extensions/{eng}"),
        "ckit-engine extension",
    )?;
    deploy_omp_pair(
        home,
        root,
        "commands/auto.md",
        ".omp/agent/commands/auto.md",
        ".omp/commands/auto.md",
        "/auto command",
    )?;
    deploy_omp_pair(
        home,
        root,
        "commands/feature.md",
        ".omp/agent/commands/feature.md",
        ".omp/commands/feature.md",
        "/feature command",
    )?;
    deploy_omp_pair(
        home,
        root,
        "commands/push-now.md",
        ".omp/agent/commands/push-now.md",
        ".omp/commands/push-now.md",
        "/push-now command",
    )?;
    deploy_omp_pair(
        home,
        root,
        "commands/pull-now.md",
        ".omp/agent/commands/pull-now.md",
        ".omp/commands/pull-now.md",
        "/pull-now command",
    )?;
    deploy_omp_pair(
        home,
        root,
        "commands/cook.md",
        ".omp/agent/commands/cook.md",
        ".omp/commands/cook.md",
        "/cook command",
    )?;
    // Shared task agents (`task {agent:"ba"}`). Global only — root None so a
    // project's own `.omp/agents/<name>.md` (packs, user overrides) is never removed;
    // omp already lets the project copy win.
    deploy_omp_pair(home, None, "agents/ba.md", ".omp/agent/agents/ba.md", "", "ba agent")?;
    ensure_gw_quota(home)?;
    ensure_board_extension(home)?;
    ensure_telegram_extension(home)
}

/// Deploy the `gw-quota` omp extension — a belowEditor widget showing the
/// active provider's usage quota: ai-gateway per-key bucket + daily
/// percentages, or the Claude subscription windows (via `omp usage --json`) for
/// `anthropic` OAuth. GLOBAL-ONLY: it lands only in
/// `~/.omp/agent/extensions/gw-quota.ts`
/// — never brand-namespaced (it is a standalone tool, not the ckit engine) and
/// never mirrored into a project. Piggybacks on `ensure_engine` so it deploys at
/// every harness path (init · global · up · auto). Idempotent (byte-identical skip).
pub(crate) fn ensure_gw_quota(home: &Path) -> Result<()> {
    deploy_omp_pair(
        home,
        None,
        "extensions/gw-quota.ts",
        ".omp/agent/extensions/gw-quota.ts",
        ".omp/extensions/gw-quota.ts",
        "gw-quota extension",
    )
}

/// Deploy the Board extension for interactive omp sessions: footer line with what
/// needs the boss, `/board` (approve / answer / retry in the terminal) and `/pms`.
/// Same file the Board's coordinator loads with `-e`; in Board step runs
/// (`CKIT_BOARD_STAGE`) it registers nothing. Global-only, idempotent.
pub(crate) fn ensure_board_extension(home: &Path) -> Result<()> {
    deploy_omp_pair(
        home,
        None,
        "extensions/ckit-board.ts",
        ".omp/agent/extensions/ckit-board.ts",
        ".omp/extensions/ckit-board.ts",
        "board extension",
    )
}

/// Deploy the Telegram bridge for interactive omp sessions: the linked session sends
/// turn results / `ask` questions to the paired chat and takes replies as user
/// messages (`/tg setup <token>`). Global-only, idempotent.
pub(crate) fn ensure_telegram_extension(home: &Path) -> Result<()> {
    deploy_omp_pair(
        home,
        None,
        "extensions/ckit-telegram.ts",
        ".omp/agent/extensions/ckit-telegram.ts",
        ".omp/extensions/ckit-telegram.ts",
        "telegram extension",
    )
}

/// One-time rebrand migration: when the binary is rebranded (`brand::NS` differs
/// from the historical `8sync`), move the `8sync`-namespaced persistent config to
/// the new namespace and remove stale deployed artifacts left under the old
/// `8sync-` filenames (the new ones deploy under `<NS>-`, so a leftover
/// `8sync-engine.ts` would make omp load the engine tools twice). AGENTS.md
/// sentinels self-heal via `skill::inject`'s legacy-aware block finder, and the
/// `~/.cache/8sync` cache dir is renamed to `~/.cache/ckit` (see `brand.rs`). No-op on
/// the default build and idempotent once migrated. Best-effort: never bails.
pub(crate) fn migrate_namespace(home: &Path) {
    if crate::brand::NS == "8sync" {
        return;
    }
    // 1. Config namespace: ~/.config/8sync → ~/.config/<NS>, kitty conf filename.
    //    Base is `~/.config` (`brand::config_dir`), NOT `dirs::config_dir()` —
    //    on macOS the latter is `~/Library/Application Support`, where an earlier
    //    build wrongly wrote config; step 1b recovers it into the XDG dir.
    {
        let cfg = crate::brand::config_dir(home).parent().map(Path::to_path_buf)
            .unwrap_or_else(|| home.join(".config"));
        // 1a. macOS recovery: pull any config an older build left under
        // `~/Library/Application Support/{8sync,<NS>}` into `~/.config/<NS>`.
        // File-level merge (not dir-rename): the target dir may already exist
        // partially (e.g. a stray models.toml), which would make a dir-rename
        // silently skip and strand global/skills.toml.
        let dst = cfg.join(crate::brand::NS);
        if let Some(mac) = dirs::config_dir().filter(|d| d != &cfg) {
            merge_dir_if_new_absent(&mac.join("8sync"), &dst);
            merge_dir_if_new_absent(&mac.join(crate::brand::NS), &dst);
        }
        merge_dir_if_new_absent(&cfg.join("8sync"), &dst);
        rename_if_new_absent(
            &cfg.join("kitty").join("8sync.conf"),
            &cfg.join("kitty").join(format!("{}.conf", crate::brand::NS)),
        );
        rename_if_new_absent(
            &cfg.join("fish/conf.d/8sync-browser.fish"),
            &cfg.join("fish/conf.d/ckit-browser.fish"),
        );
        // 3. Old systemd user timer (the NS-named unit installs on next `up --timer`).
        let unit_dir = cfg.join("systemd/user");
        if unit_dir.join("8sync-harness-up.timer").exists() {
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "disable", "--now", "8sync-harness-up.timer"])
                .status();
            let _ = std::fs::remove_file(unit_dir.join("8sync-harness-up.service"));
            let _ = std::fs::remove_file(unit_dir.join("8sync-harness-up.timer"));
        }
        // Local-model services (`8sync-llm-<name>.service`): rename to the
        // `ckit-llm-` name `harness local-model` manages, keeping them enabled.
        for entry in std::fs::read_dir(&unit_dir).into_iter().flatten().flatten() {
            let old = entry.file_name().to_string_lossy().into_owned();
            let Some(rest) = old.strip_prefix("8sync-llm-") else { continue };
            let new = format!("ckit-llm-{rest}");
            if unit_dir.join(&new).exists() {
                continue;
            }
            let systemctl = |args: &[&str]| {
                let _ = std::process::Command::new("systemctl").arg("--user").args(args).output();
            };
            systemctl(&["disable", "--now", &old]);
            if std::fs::rename(entry.path(), unit_dir.join(&new)).is_ok() {
                systemctl(&["daemon-reload"]);
                systemctl(&["enable", "--now", &new]);
            }
        }
    }
    // Cache namespace: ~/.cache/8sync → ~/.cache/ckit (whole-dir rename — the
    // cache holds subdirs like models/ and locate-anything/ with expensive GGUF
    // downloads, so the file-level merge helper won't move them). Guarded to run
    // only when the new dir is absent, so a fresh cache is never clobbered.
    rename_if_new_absent(&home.join(".cache/8sync"), &home.join(".cache/ckit"));
    // 2. Stale global deployed artifacts under the old `8sync-` names.
    for stale in [
        home.join(".omp/hooks/pre/8sync-recall.ts"),
        home.join(".omp/agent/extensions/8sync-engine.ts"),
        home.join(".omp/agent/extensions/8sync-workflow.ts"),
    ] {
        let _ = std::fs::remove_file(&stale);
    }
}

/// `rename(old → new)` only when the old path exists and the new one does not —
/// so a rebrand migrates once and never clobbers freshly-written state.
fn rename_if_new_absent(old: &Path, new: &Path) {
    if old.exists() && !new.exists() {
        let _ = std::fs::rename(old, new);
    }
}

/// Migrate every top-level file from `old` dir into `new`, moving only entries
/// the destination lacks — so a partially-populated `new` (e.g. a stray
/// models.toml) never blocks recovery of the rest, and never clobbers config
/// the current build already wrote. Skips `*.bak`. Best-effort; leaves `old`.
fn merge_dir_if_new_absent(old: &Path, new: &Path) {
    let Ok(entries) = std::fs::read_dir(old) else { return };
    let _ = std::fs::create_dir_all(new);
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name();
        if name.to_string_lossy().ends_with(".bak") {
            continue;
        }
        let dest = new.join(&name);
        if !dest.exists() {
            let _ = std::fs::rename(entry.path(), &dest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_home(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ckit-deploy-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".omp/agent")).unwrap();
        dir
    }

    fn env_for(home: &Path) -> env_detect::Env {
        env_detect::Env { home: home.to_path_buf(), xdg_config: home.join(".config"), os_id: String::new() }
    }

    fn write_mcp(home: &Path, v: serde_json::Value) {
        std::fs::write(home.join(".omp/agent/mcp.json"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    }

    fn servers(home: &Path) -> serde_json::Value {
        let s = std::fs::read_to_string(home.join(".omp/agent/mcp.json")).unwrap();
        serde_json::from_str::<serde_json::Value>(&s).unwrap()["mcpServers"].clone()
    }

    #[test]
    fn serena_written_by_ckit_is_removed_until_switched_on() {
        let home = temp_home("serena-default");
        let pms = serde_json::json!({ "type": "stdio", "command": "node", "args": ["pms.js"] });
        write_mcp(
            &home,
            serde_json::json!({ "mcpServers": { "pms": pms, "serena": stdio_entry("uvx", &SERENA_ARGS, &SERENA_ENV) } }),
        );
        ensure_serena_mcp(&env_for(&home)).unwrap();
        assert_eq!(servers(&home), serde_json::json!({ "pms": pms }));
        assert!(home.join(".omp/agent/mcp.json.bak").is_file());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn serena_from_an_older_ckit_is_removed_too() {
        let home = temp_home("serena-legacy");
        write_mcp(&home, serde_json::json!({ "mcpServers": { "serena": stdio_entry("uvx", SERENA_LEGACY_ARGS[2], &[]) } }));
        ensure_serena_mcp(&env_for(&home)).unwrap();
        assert_eq!(servers(&home), serde_json::json!({}));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_serena_entry_the_user_wrote_is_kept() {
        let home = temp_home("serena-custom");
        let own = serde_json::json!({ "type": "stdio", "command": "serena", "args": ["start-mcp-server"] });
        write_mcp(&home, serde_json::json!({ "mcpServers": { "serena": own } }));
        ensure_serena_mcp(&env_for(&home)).unwrap();
        assert_eq!(servers(&home), serde_json::json!({ "serena": own }));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn codegraph_from_an_older_ckit_stops_sending_its_instructions() {
        let home = temp_home("codegraph-legacy");
        write_mcp(
            &home,
            serde_json::json!({ "mcpServers": { "codegraph": stdio_entry("codegraph", &["serve", "--mcp"], &[]) } }),
        );
        register_codegraph_mcp(&home).unwrap();
        assert_eq!(
            servers(&home)["codegraph"],
            serde_json::json!({ "type": "stdio", "command": "codegraph", "args": ["serve", "--mcp"], "instructions": false })
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_codegraph_entry_the_user_wrote_is_kept() {
        let home = temp_home("codegraph-custom");
        let own = serde_json::json!({ "type": "stdio", "command": "codegraph", "args": ["serve", "--mcp", "--no-watch"] });
        write_mcp(&home, serde_json::json!({ "mcpServers": { "codegraph": own } }));
        register_codegraph_mcp(&home).unwrap();
        assert_eq!(servers(&home)["codegraph"], own);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn switching_a_server_on_and_off_is_remembered_per_server() {
        let home = temp_home("optin");
        assert!(!mcp_opted_in(&home, "serena"));
        set_mcp_opted_in(&home, "serena", true).unwrap();
        set_mcp_opted_in(&home, "codebase-memory-mcp", true).unwrap();
        set_mcp_opted_in(&home, "serena", false).unwrap();
        assert!(!mcp_opted_in(&home, "serena"));
        assert!(mcp_opted_in(&home, "codebase-memory-mcp"));
        let _ = std::fs::remove_dir_all(&home);
    }
}

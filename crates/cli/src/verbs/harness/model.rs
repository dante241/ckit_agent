//! `8sync harness model` — view / edit the adaptive-model config.
//!
//! Two layers, one command:
//!   • `~/.config/8sync/models.toml` — 8sync's own per-task routing (which model
//!     `8sync ai`/`8sync .`/`/auto` steer omp toward).
//!   • `~/.omp/agent/config.yml` `modelRoles` — omp's OWN role routing (the
//!     `/model` picker: default·smol·slow·vision·plan·designer·commit·tiny·task·
//!     advisor + `task.agentModelOverrides.reviewer`). This is what actually
//!     drives every omp session.
//!
//! The **combo preset** `8sync harness model <strong>+<cheap>` (e.g.
//! `claude+glm`, or `model=claude+glm`) sets ALL roles across two providers in
//! one shot — the optimal split: the cheap model does the mechanical bulk
//! (default/task/smol/tiny/commit/advisor), the strong model does the thinking
//! (vision/slow high · plan/designer/reviewer xhigh). Keeps both layers in sync.
//!
//! **Presets** `8sync harness model save <name>` / `use <name>` snapshot and
//! restore the whole `modelRoles` block (`~/.config/8sync/model-presets/`), so
//! switching between hand-tuned role sets is one command.
use anyhow::Result;

use crate::{assets, env_detect, ui};

const ROLE_KEYS: &[&str] = &["default", "plan", "smol", "slow"];

pub(crate) fn harness_model(env: &env_detect::Env, args: &[String]) -> Result<()> {
    // Same path `ModelConfig::load()` reads; `$XDG_CONFIG_HOME` would diverge.
    let path = crate::brand::config_dir(&env.home).join("models.toml");
    let omp_cfg = env.home.join(".omp/agent/config.yml");
    // Seed the user file from the embedded default on first touch.
    if !path.exists() {
        if let (Some(def), Some(parent)) = (assets::read("configs/models.toml"), path.parent()) {
            std::fs::create_dir_all(parent)?;
            std::fs::write(&path, def)?;
        }
    }

    // Combo preset: `harness model claude+glm` (or `model=claude+glm`).
    if args.len() == 1 && args[0].contains('+') {
        return apply_combo(&path, &omp_cfg, &args[0]);
    }

    // `harness model advisor <on|off>`: top-level bool, not a [tasks] entry —
    // under a section it would parse fine and silently leave the advisor on.
    if args.len() == 2 && args[0].trim() == "advisor" {
        let on = match args[1].trim().to_ascii_lowercase().as_str() {
            "on" | "true" | "1" | "yes" => true,
            "off" | "false" | "0" | "no" => false,
            other => anyhow::bail!("advisor expects on|off, got `{other}`"),
        };
        set_advisor_toml(&path, on)?;
        ui::ok(&format!("advisor = {on} → {}", path.display()));
        ui::info("takes effect on the next `8sync .`/`8sync new`/`8sync ai` launch (restart running omp sessions).");
        return Ok(());
    }

    // `harness model save|use <name>`: snapshot / restore omp's whole
    // `modelRoles` block. Checked before set mode, which takes any `<k> <v>`.
    if args.len() == 2 && matches!(args[0].trim(), "save" | "use") {
        let dir = crate::brand::config_dir(&env.home).join("model-presets");
        let name = args[1].trim();
        return if args[0].trim() == "save" {
            save_preset(&dir, &omp_cfg, name)
        } else {
            use_preset(&dir, &omp_cfg, name)
        };
    }

    // Set mode: `harness model <key> <value>` (single 8sync-routing key).
    if args.len() >= 2 {
        let key = args[0].trim().to_string();
        let val = args[1..].join(" ").trim().to_string();
        let section = if ROLE_KEYS.contains(&key.as_str()) { "roles" } else { "tasks" };
        set_model_toml(&path, section, &key, &val)?;
        ui::ok(&format!("set [{}].{} = \"{}\" → {}", section, key, val, path.display()));
        ui::info("re-run `8sync harness model` to view; takes effect on the next `8sync ai`/`8sync .`/`/auto`.");
        return Ok(());
    }

    // View mode.
    ui::header("8sync harness model — adaptive model routing");
    let cfg = crate::models::ModelConfig::load();
    let shown = |s: &str| if s.is_empty() { "(omp default)".to_string() } else { s.to_string() };
    println!("  8sync config: {}", path.display());
    println!(
        "  advisor = {}  (omp --advisor per-turn reviewer; `{} harness model advisor on|off`)",
        if cfg.advisor { "on" } else { "off" },
        crate::brand::CMD
    );
    println!();
    println!("  [roles]  (8sync → omp --plan/--smol/--slow + main)");
    println!("   default = {}", shown(&cfg.roles.default));
    println!("   plan    = {}", shown(&cfg.roles.plan));
    println!("   smol    = {}", shown(&cfg.roles.smol));
    println!("   slow    = {}", shown(&cfg.roles.slow));
    println!();
    println!("  [tasks]  (per-prompt class → model)");
    if cfg.tasks.is_empty() {
        println!("   (none — falls back to roles.default)");
    } else {
        for (k, v) in &cfg.tasks {
            println!("   {:<8} = {}", k, shown(v));
        }
    }
    println!();
    print_omp_roles(&omp_cfg);
    let presets = preset_names(&crate::brand::config_dir(&env.home).join("model-presets"));
    ui::info(&format!(
        "presets: 8sync harness model save <name> | use <name>   (saved: {})",
        if presets.is_empty() { "none".to_string() } else { presets.join(", ") }
    ));
    ui::info("combo: 8sync harness model claude+glm   (set ALL omp roles: opus=thinking, glm=mechanical)");
    ui::info("aliases: claude|opus → anthropic/claude-opus-4-8 · sonnet → sonnet-5 · glm|zai → zai/glm-5.2");
    ui::info("one role: 8sync harness model <default|plan|smol|slow | review|debug|code|trivial> <model>");
    ui::info("advisor:  8sync harness model advisor on|off");
    Ok(())
}

/// Apply a two-model preset across every omp role + the 8sync routing layer.
/// `combo` = `<strong>+<cheap>` (e.g. `claude+glm`). Strong carries the thinking
/// roles (xhigh on plan/designer/reviewer); cheap carries the mechanical bulk.
fn apply_combo(toml_path: &std::path::Path, omp_cfg: &std::path::Path, combo: &str) -> Result<()> {
    let (a, b) = combo.split_once('+').unwrap();
    let (strong, cheap) = (resolve_alias(a.trim()), resolve_alias(b.trim()));
    if strong.is_empty() || cheap.is_empty() {
        anyhow::bail!("combo must be <strong>+<cheap>, e.g. claude+glm");
    }

    // omp modelRoles — the optimal split. `high` general, `xhigh` on the three
    // roles the strong model must nail (plan/designer/reviewer), `minimal` on the
    // cheap micro-roles (titles/commit/tiny). advisor stays bare (frequent → cheap).
    let roles: Vec<(&str, String)> = vec![
        ("default", format!("{cheap}:high")),
        ("task", format!("{cheap}:high")),
        ("smol", format!("{cheap}:minimal")),
        ("tiny", format!("{cheap}:minimal")),
        ("commit", format!("{cheap}:minimal")),
        ("advisor", cheap.clone()),
        ("vision", format!("{strong}:high")),
        ("slow", format!("{strong}:high")),
        ("plan", format!("{strong}:xhigh")),
        ("designer", format!("{strong}:xhigh")),
    ];
    let reviewer = format!("{strong}:xhigh");
    apply_omp_roles(omp_cfg, &roles, &reviewer)?;

    // Keep 8sync's own routing (models.toml) consistent with the split.
    let (s, c) = (short_name(&strong), short_name(&cheap));
    for (k, v) in [("default", &c), ("plan", &s), ("smol", &c), ("slow", &s)] {
        set_model_toml(toml_path, "roles", k, v)?;
    }
    for (k, v) in [("plan", &s), ("review", &s), ("debug", &s), ("code", &c), ("trivial", &c)] {
        set_model_toml(toml_path, "tasks", k, v)?;
    }

    ui::ok(&format!("applied combo: strong={strong}  cheap={cheap}"));
    println!();
    println!("  omp modelRoles → {}", omp_cfg.display());
    for (k, v) in &roles {
        println!("   {:<9} = {}", k, v);
    }
    println!("   {:<9} = {}   (task.agentModelOverrides)", "reviewer", reviewer);
    println!();
    println!("  8sync routing → {}", toml_path.display());
    println!("   roles: default={c} plan={s} smol={c} slow={s}");
    println!("   tasks: plan/review/debug={s} · code/trivial={c}");
    println!();
    ui::info("takes effect on the NEXT omp session (start a new `8sync ai`/`8sync .`).");
    ui::info("tweak one role: 8sync harness model plan <model>  ·  view: 8sync harness model");
    Ok(())
}

/// Friendly alias → concrete omp model id. Anything with a `/` is passed through
/// as an explicit id. Unknown bare tokens pass through (omp resolves fuzzily).
fn resolve_alias(tok: &str) -> String {
    if tok.contains('/') {
        return tok.to_string();
    }
    match tok.to_ascii_lowercase().as_str() {
        "claude" | "opus" | "anthropic" => "anthropic/claude-opus-4-8".to_string(),
        "sonnet" => "anthropic/claude-sonnet-5".to_string(),
        "haiku" => "anthropic/claude-haiku-4-5-20251001".to_string(),
        "glm" | "zai" => "zai/glm-5.2".to_string(),
        other => other.to_string(),
    }
}

/// Short label for the 8sync models.toml layer (omp resolves it fuzzily).
fn short_name(id: &str) -> String {
    let low = id.to_ascii_lowercase();
    for k in ["opus", "sonnet", "haiku", "glm"] {
        if low.contains(k) {
            return k.to_string();
        }
    }
    id.to_string()
}

/// Print the current omp `modelRoles` + reviewer override from config.yml, so
/// the view answers "which model does omp actually use per role?".
fn print_omp_roles(omp_cfg: &std::path::Path) {
    if !omp_cfg.exists() {
        return;
    }
    let omp = crate::models::OmpRoles::load(omp_cfg);
    println!("  omp modelRoles: {}", omp_cfg.display());
    for (k, v) in &omp.roles {
        println!("   {k}: {v}");
    }
    if let Some(rv) = &omp.reviewer {
        println!("   reviewer: {rv}   (subagent)");
    }
    if omp.roles.is_empty() && omp.reviewer.is_none() {
        println!("   (none set — omp uses its bundled defaults)");
    }
    println!();
}

/// Line range of the top-level `modelRoles:` block (header + indented body).
fn roles_block(lines: &[String]) -> Option<std::ops::Range<usize>> {
    let s = lines.iter().position(|l| l.starts_with("modelRoles:"))?;
    let mut e = s + 1;
    while e < lines.len() && lines[e].starts_with([' ', '\t']) {
        e += 1;
    }
    Some(s..e)
}

fn write_lines(path: &std::path::Path, lines: &[String]) -> Result<()> {
    let mut out = lines.join("\n");
    out.push('\n');
    std::fs::write(path, out)?;
    Ok(())
}

fn preset_path(dir: &std::path::Path, name: &str) -> Result<std::path::PathBuf> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        anyhow::bail!("preset name must be [A-Za-z0-9_-], got `{name}`");
    }
    Ok(dir.join(format!("{name}.yml")))
}

fn preset_names(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "yml"))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    names.sort();
    names
}

/// Snapshot the live omp `modelRoles` block into `<dir>/<name>.yml`, verbatim.
fn save_preset(dir: &std::path::Path, omp_cfg: &std::path::Path, name: &str) -> Result<()> {
    let path = preset_path(dir, name)?;
    let raw = std::fs::read_to_string(omp_cfg)
        .map_err(|e| anyhow::anyhow!("cannot read {}: {e}", omp_cfg.display()))?;
    let lines: Vec<String> = raw.lines().map(String::from).collect();
    let Some(r) = roles_block(&lines) else {
        anyhow::bail!("no modelRoles block in {} — nothing to save", omp_cfg.display());
    };
    std::fs::create_dir_all(dir)?;
    write_lines(&path, &lines[r])?;
    ui::ok(&format!("saved preset `{name}` → {}", path.display()));
    ui::info(&format!("restore: 8sync harness model use {name}   ·   the file is plain YAML, edit it freely"));
    Ok(())
}

/// Replace the live omp `modelRoles` block with a saved preset; every other
/// config key is left untouched.
fn use_preset(dir: &std::path::Path, omp_cfg: &std::path::Path, name: &str) -> Result<()> {
    let path = preset_path(dir, name)?;
    let Ok(raw) = std::fs::read_to_string(&path) else {
        let saved = preset_names(dir);
        anyhow::bail!(
            "no preset `{name}` (saved: {})",
            if saved.is_empty() { "none".to_string() } else { saved.join(", ") }
        );
    };
    let block: Vec<String> = raw.lines().filter(|l| !l.trim().is_empty()).map(String::from).collect();
    // A hand-edited preset with a stray top-level line would inject a foreign
    // key into config.yml.
    let valid = block.first().is_some_and(|l| l.trim_end() == "modelRoles:")
        && block[1..].iter().all(|l| l.starts_with([' ', '\t']));
    if !valid || block.len() < 2 {
        anyhow::bail!("{} is not a `modelRoles:` block — nothing written", path.display());
    }

    let mut lines: Vec<String> = std::fs::read_to_string(omp_cfg)
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect();
    match roles_block(&lines) {
        Some(r) => {
            lines.splice(r, block);
        }
        None => {
            lines.splice(0..0, block);
        }
    }
    if let Some(parent) = omp_cfg.parent() {
        std::fs::create_dir_all(parent)?;
    }
    write_lines(omp_cfg, &lines)?;
    ui::ok(&format!("applied preset `{name}`"));
    println!();
    print_omp_roles(omp_cfg);
    ui::info("takes effect on the NEXT omp session (start a new `8sync ai`/`8sync .`).");
    Ok(())
}

/// Rewrite the `modelRoles:` block + `task.agentModelOverrides.reviewer` in an
/// omp `config.yml`, preserving every other key — including roles already in
/// the block that `roles` does not name (memory, web, custom roles).
/// Line-based (no serde_yaml dep): the file is machine-written and flat, so
/// block replacement is robust and keeps the user's layout for the keys we
/// don't touch.
fn apply_omp_roles(
    omp_cfg: &std::path::Path,
    roles: &[(&str, String)],
    reviewer: &str,
) -> Result<()> {
    if let Some(parent) = omp_cfg.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let raw = std::fs::read_to_string(omp_cfg).unwrap_or_default();
    let mut lines: Vec<String> = raw.lines().map(String::from).collect();

    // Fresh modelRoles block.
    let mut block = vec!["modelRoles:".to_string()];
    for (k, v) in roles {
        block.push(format!("  {k}: {v}"));
    }

    // Replace the existing top-level `modelRoles:` block, else prepend it.
    match roles_block(&lines) {
        Some(r) => {
            for l in &lines[r.start + 1..r.end] {
                let key = l.trim().split(':').next().unwrap_or("");
                if !key.is_empty() && !roles.iter().any(|(k, _)| *k == key) {
                    block.push(l.clone());
                }
            }
            lines.splice(r, block);
        }
        None => {
            lines.splice(0..0, block);
        }
    }

    // Reviewer subagent override (nested task.agentModelOverrides.reviewer).
    let rline = format!("    reviewer: {reviewer}");
    if let Some(p) = lines
        .iter()
        .position(|l| l.starts_with([' ', '\t']) && l.trim_start().starts_with("reviewer:"))
    {
        lines[p] = rline;
    } else if let Some(tp) = lines
        .iter()
        .position(|l| !l.starts_with([' ', '\t']) && l.trim_start().starts_with("task:"))
    {
        lines.splice(tp + 1..tp + 1, vec!["  agentModelOverrides:".to_string(), rline]);
    } else {
        lines.push("task:".to_string());
        lines.push("  agentModelOverrides:".to_string());
        lines.push(rline);
    }

    write_lines(omp_cfg, &lines)
}

/// Set `[section].key = value` in a `models.toml` document, creating the table
/// and section as needed, then write it back. Shared by the CLI set mode and
/// the `harness web` `POST /api/models` handler so both edit the toml identically.
pub(crate) fn set_model_toml(
    path: &std::path::Path,
    section: &str,
    key: &str,
    value: &str,
) -> Result<()> {
    let mut doc = read_models_doc(path)?;
    let tbl = doc
        .as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("models.toml is not a table"))?;
    let sect = tbl
        .entry(section.to_string())
        .or_insert_with(|| toml::Value::Table(Default::default()));
    sect.as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("[{}] is not a table", section))?
        .insert(key.to_string(), toml::Value::String(value.to_string()));
    std::fs::write(path, toml::to_string(&doc)?)?;
    Ok(())
}

/// Set the top-level `advisor = <bool>` in a `models.toml` document, keeping
/// every other key, then write it back.
pub(crate) fn set_advisor_toml(path: &std::path::Path, on: bool) -> Result<()> {
    let mut doc = read_models_doc(path)?;
    doc.as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("models.toml is not a table"))?
        .insert("advisor".to_string(), toml::Value::Boolean(on));
    std::fs::write(path, toml::to_string(&doc)?)?;
    Ok(())
}

/// Bare model names earlier ckit releases shipped in `models.toml`. omp matched
/// them to the gateway providers of the old `models.yml`; the gateway extension's
/// models do not win that match, so `opus` lands on the built-in `anthropic`
/// provider and `glm` on `alibaba-token-plan`, neither holding a key here.
const RETIRED_SHORT_NAMES: [&str; 2] = ["glm", "opus"];

/// `harness global`: point the retired short names in `models.toml` at the
/// shipped default for that key (`[tasks] plan` → `@plan`, `[roles]` → omp's own).
pub(crate) fn retire_short_names(home: &std::path::Path) {
    let path = crate::brand::config_dir(home).join("models.toml");
    match retire_short_names_in(&path) {
        Ok(keys) if !keys.is_empty() => ui::ok(&format!(
            "{}: {} now follow omp's modelRoles (bare glm/opus no longer reach the team gateway)",
            path.display(),
            keys.join(", ")
        )),
        Ok(_) => {}
        Err(e) => ui::warn(&format!("{e:#}")),
    }
}

/// The `section.key`s rewritten; the file is written only when there is one.
fn retire_short_names_in(path: &std::path::Path) -> Result<Vec<String>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut doc = read_models_doc(path)?;
    let shipped = assets::read("configs/models.toml").and_then(|s| toml::from_str::<toml::Value>(&s).ok());
    let mut changed = Vec::new();
    for section in ["roles", "tasks"] {
        let Some(tbl) = doc.get_mut(section).and_then(toml::Value::as_table_mut) else { continue };
        for (key, value) in tbl.iter_mut() {
            if !value.as_str().is_some_and(|v| RETIRED_SHORT_NAMES.contains(&v.trim())) {
                continue;
            }
            let default = shipped.as_ref().and_then(|s| s.get(section)?.get(key)?.as_str()).unwrap_or("");
            *value = toml::Value::String(default.to_string());
            changed.push(format!("{section}.{key}"));
        }
    }
    if !changed.is_empty() {
        std::fs::write(path, toml::to_string(&doc)?)?;
    }
    Ok(changed)
}

/// Parse `models.toml` for an edit. A missing file is an empty table; an
/// unparsable one is an error, so a typo never gets every other key wiped.
fn read_models_doc(path: &std::path::Path) -> Result<toml::Value> {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    toml::from_str(&raw)
        .map_err(|e| anyhow::anyhow!("{} is not valid TOML — fix it first, nothing written: {e}", path.display()))
}

#[cfg(test)]
mod advisor_tests {
    use super::*;

    #[test]
    fn advisor_off_disables_launch_flag_and_keeps_routing() {
        let dir = std::env::temp_dir().join(format!("ckit-advisor-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("models.toml");
        // File ends inside [tasks]: an appended key would land in that table.
        std::fs::write(&p, "[roles]\nplan = \"opus\"\n\n[tasks]\ncode = \"glm\"\n").unwrap();

        set_advisor_toml(&p, false).unwrap();
        let cfg: crate::models::ModelConfig =
            toml::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert!(!cfg.advisor);
        assert!(!cfg.resume_flags().iter().any(|f| f == "--advisor"));
        assert_eq!(cfg.roles.plan, "opus");
        assert_eq!(cfg.tasks.get("code").map(String::as_str), Some("glm"));
        assert!(!cfg.tasks.contains_key("advisor"));

        set_advisor_toml(&p, true).unwrap();
        let cfg: crate::models::ModelConfig =
            toml::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert!(cfg.resume_flags().iter().any(|f| f == "--advisor"));

        // A typo must fail the toggle, not wipe the user's roles/tasks.
        let broken = "[roles]\nplan = \"opus\n";
        std::fs::write(&p, broken).unwrap();
        assert!(set_advisor_toml(&p, false).is_err());
        assert!(set_model_toml(&p, "tasks", "code", "glm").is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), broken);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn retired_short_names_follow_omp_roles_and_full_ids_stay() {
        let dir = std::env::temp_dir().join(format!("ckit-retire-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("models.toml");
        std::fs::write(
            &p,
            "advisor = false\n[roles]\nplan = \"opus\"\nslow = \"cloudgo-cc/claude-opus-5-5:high\"\n\
             [tasks]\nplan = \"glm\"\nreview = \"opus\"\ncode = \"@task\"\n",
        )
        .unwrap();

        let mut changed = retire_short_names_in(&p).unwrap();
        changed.sort();
        assert_eq!(changed, ["roles.plan", "tasks.plan", "tasks.review"]);
        let cfg: crate::models::ModelConfig = toml::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert!(!cfg.advisor);
        assert_eq!(cfg.roles.plan, "");
        assert_eq!(cfg.roles.slow, "cloudgo-cc/claude-opus-5-5:high");
        assert_eq!(cfg.tasks["plan"], "@plan");
        assert_eq!(cfg.tasks["review"], "@slow");
        assert_eq!(cfg.tasks["code"], "@task");

        // Nothing left to retire: the file is not rewritten.
        let before = std::fs::read_to_string(&p).unwrap();
        assert!(retire_short_names_in(&p).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), before);
        assert!(retire_short_names_in(&dir.join("missing.toml")).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod roles_tests {
    use super::*;

    #[test]
    fn combo_keeps_unowned_roles_and_preset_restores_the_block() {
        let dir = std::env::temp_dir().join(format!("ckit-roles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("config.yml");
        let original = "theme: dark\nmodelRoles:\n  default: a/x:high\n  memory: b/y:medium\n  web: web/parallel\nretry:\n  fallbackChains:\n    a/x:\n      - a/x\n";
        std::fs::write(&cfg, original).unwrap();

        save_preset(&dir, &cfg, "mine").unwrap();

        apply_omp_roles(&cfg, &[("default", "c/z:high".to_string())], "c/z:xhigh").unwrap();
        let after = std::fs::read_to_string(&cfg).unwrap();
        assert!(after.contains("  default: c/z:high\n"));
        assert!(!after.contains("a/x:high"));
        assert!(after.contains("  memory: b/y:medium\n"));
        assert!(after.contains("  web: web/parallel\n"));

        // Restoring swaps only the roles block: the reviewer override the combo
        // added and every unrelated key stay.
        use_preset(&dir, &cfg, "mine").unwrap();
        let restored = std::fs::read_to_string(&cfg).unwrap();
        assert!(restored.starts_with("theme: dark\nmodelRoles:\n  default: a/x:high\n  memory: b/y:medium\n  web: web/parallel\nretry:\n"));
        assert!(restored.contains("    reviewer: c/z:xhigh\n"));

        // A preset that is not a roles block must not touch config.yml.
        std::fs::write(dir.join("bad.yml"), "modelRoles:\n  default: a/x\ntheme: light\n").unwrap();
        assert!(use_preset(&dir, &cfg, "bad").is_err());
        assert!(use_preset(&dir, &cfg, "../config").is_err());
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), restored);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! `8sync harness bench` — deterministic benchmark of the loop-engineering
//! context budget. Measures what the ckit layer puts into EVERY session
//! (force-load prefix + APPEND_SYSTEM + the STATE recall the hook injects)
//! versus what is read only on demand (skill bodies, memory files), plus a
//! KV-cache stable-prefix gate. No model calls → fully reproducible.
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::verbs::skill::discover::detect_current_project_root;
use crate::verbs::skill::inject::{build_force_load, ForceLoadStats};
use crate::verbs::skill::meta::meta_for_dir;
use crate::{env_detect, ui};

/// Rough token estimate (~chars/4, the standard heuristic). Deterministic; for
/// RELATIVE comparison across phases, not billing accuracy.
fn tok(chars: usize) -> usize {
    chars.div_ceil(4)
}

/// Char count of a skill's SKILL.md body — what the model reads when it loads
/// the skill (the unit progressive disclosure defers).
fn body_chars(dir: &Path) -> usize {
    let (_m, entry) = meta_for_dir(dir);
    std::fs::read_to_string(dir.join(entry))
        .map(|s| s.chars().count())
        .unwrap_or(0)
}

/// Total bytes of every file under `dir` — the full footprint that becomes
/// reachable once a skill is triggered (SKILL.md + references/ + scripts/).
fn dir_bytes(dir: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for e in rd.flatten() {
        match e.metadata() {
            Ok(md) if md.is_dir() => total += dir_bytes(&e.path()),
            Ok(md) => total += md.len(),
            Err(_) => {}
        }
    }
    total
}

fn sum_body(dirs: &[PathBuf]) -> usize {
    dirs.iter().map(|d| body_chars(d)).sum()
}
fn sum_dir(dirs: &[PathBuf]) -> u64 {
    dirs.iter().map(|d| dir_bytes(d)).sum()
}
fn kb(bytes: u64) -> String {
    format!("{:.0} KB", bytes as f64 / 1024.0)
}
fn names(dirs: &[PathBuf]) -> String {
    dirs.iter()
        .filter_map(|d| d.file_name().and_then(|s| s.to_str()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Memory files under `agents/`. Only STATE's head is injected (see `recall_chars`);
/// the files themselves enter the context when the agent opens them.
const MEMORY_FILES: [&str; 6] = ["PROJECT.md", "KNOWLEDGE.md", "STATE.md", "DECISIONS.md", "PREFERENCES.md", "PLAYBOOKS.md"];

fn memory_chars(root: &Path) -> usize {
    MEMORY_FILES
        .iter()
        .map(|f| {
            std::fs::read_to_string(root.join("agents").join(f))
                .map(|s| s.chars().count())
                .unwrap_or(0)
        })
        .sum()
}

/// The recall hook (`assets/hooks/ckit-recall.ts`) injects a fixed header plus
/// the `Current step` and `Next` sections of STATE, cut at this many chars.
const RECALL_CAP: usize = 4000;
const RECALL_HEADER_CHARS: usize = 209;

/// One `## <heading>` section as the hook grabs it: from the heading through
/// the start of the next `## ` heading, trimmed.
fn state_section<'a>(md: &'a str, heading: &str) -> &'a str {
    let Some(start) = md.find(&format!("## {heading}")) else {
        return "";
    };
    let rest = &md[start..];
    let end = rest.find("\n## ").map_or(rest.len(), |i| i + 4);
    rest[..end].trim()
}

/// Chars the recall hook would inject before its cap (0 without a STATE head).
fn recall_chars(root: &Path) -> usize {
    let md = ["agents/STATE.md", "su-code/STATE.md"]
        .iter()
        .find_map(|p| std::fs::read_to_string(root.join(p)).ok())
        .unwrap_or_default();
    let sections: Vec<&str> =
        ["Current step", "Next"].iter().map(|h| state_section(&md, h)).filter(|s| !s.is_empty()).collect();
    if sections.is_empty() {
        return 0;
    }
    RECALL_HEADER_CHARS + sections.join("\n\n").chars().count()
}

/// Advisory when STATE's head is longer than the hook's cap: the tail is cut,
/// so a session never sees it.
pub(crate) fn recall_advice(recall_chars: usize) -> Option<String> {
    if recall_chars <= RECALL_CAP {
        return None;
    }
    Some(format!(
        "STATE recall is cut: `Current step` + `Next` = {recall_chars} chars, the hook injects the first {RECALL_CAP} — the rest reaches no session. Move finished items out of agents/STATE.md"
    ))
}

#[derive(serde::Serialize)]
pub(crate) struct BenchMetrics {
    pub upfront: usize,
    pub deferred: usize,
    pub force_load_prefix: usize,
    pub append_system_tok: usize,
    pub recall_tok: usize,
    pub core_tok: usize,
    pub specialist_tok: usize,
    pub ondemand_tok: usize,
    pub memory_tok: usize,
    pub naive_tok: usize,
    pub a2_saved_pct: usize,
    pub a1_pass: bool,
    /// Set when STATE's head exceeds what the recall hook injects.
    pub recall_advice: Option<String>,
}

/// The budget of `root`, shared by the CLI report and the dashboard (`/api/bench`).
fn measure(home: &Path, root: &Path) -> (BenchMetrics, ForceLoadStats) {
    let st = build_force_load(home, root);
    // Paid every session: the AGENTS.md block, APPEND_SYSTEM, the recall injection.
    let force_load_prefix = tok(st.block.chars().count());
    let append_system_tok = tok(
        std::fs::read_to_string(home.join(".omp/agent/APPEND_SYSTEM.md")).map(|s| s.chars().count()).unwrap_or(0),
    );
    let recall = recall_chars(root);
    let recall_tok = tok(recall.min(RECALL_CAP));
    let upfront = force_load_prefix + append_system_tok + recall_tok;
    // Read only when a task triggers it.
    let core_tok = tok(sum_body(&st.core));
    let specialist_tok = tok(sum_body(&st.specialist));
    let ondemand_tok = tok(sum_body(&st.ondemand));
    let memory_tok = tok(memory_chars(root));
    // Naive baseline: every always-on body (CORE + SPECIALIST) upfront.
    let naive_tok = upfront + core_tok + specialist_tok;
    let a2_saved_pct = if naive_tok > 0 { (naive_tok - upfront) * 100 / naive_tok } else { 0 };
    // A1 gate: rebuilding the block must be byte-identical (no volatile content
    // → KV-cache safe). Regression guard if a timestamp ever leaks back in.
    let a1_pass = build_force_load(home, root).block == st.block;
    let metrics = BenchMetrics {
        upfront,
        deferred: core_tok + specialist_tok + ondemand_tok + memory_tok,
        force_load_prefix,
        append_system_tok,
        recall_tok,
        core_tok,
        specialist_tok,
        ondemand_tok,
        memory_tok,
        naive_tok,
        a2_saved_pct,
        a1_pass,
        recall_advice: recall_advice(recall),
    };
    (metrics, st)
}

pub(crate) fn harness_bench(env: &env_detect::Env) -> Result<()> {
    ui::header("8sync harness bench — loop-engineering context budget");
    let Some(root) = detect_current_project_root() else {
        ui::warn("not inside a project — cd into a repo root and re-run");
        return Ok(());
    };
    let (m, st) = measure(&env.home, &root);
    // Full on-disk footprint reachable on trigger.
    let (core_fp, spec_fp, on_fp) = (sum_dir(&st.core), sum_dir(&st.specialist), sum_dir(&st.ondemand));

    println!();
    println!("  project: {}", root.display());
    println!();
    println!("  ── UPFRONT — what ckit adds to EVERY session ────────────────");
    println!("   force-load prefix        ~{:>6} tok", m.force_load_prefix);
    println!("   APPEND_SYSTEM.md         ~{:>6} tok", m.append_system_tok);
    println!("   STATE recall (hook)      ~{:>6} tok", m.recall_tok);
    println!("   ─────────────────────────────────────────");
    println!("   UPFRONT TOTAL            ~{:>6} tok", m.upfront);
    println!("   (omp's own prompt, tool schemas, skill list and rules come on top)");
    println!();
    println!("  ── DEFERRED — read only when a task triggers it ─────────────");
    println!("   CORE bodies ({:>2})         ~{:>6} tok   [{}]", st.core.len(), m.core_tok, names(&st.core));
    println!("   SPECIALIST bodies ({:>2})   ~{:>6} tok   [{}]", st.specialist.len(), m.specialist_tok, names(&st.specialist));
    println!("   on-demand bodies  ({:>2})   ~{:>6} tok", st.ondemand.len(), m.ondemand_tok);
    println!("   memory files ({:>2})        ~{:>6} tok   [agents/*.md]", MEMORY_FILES.len(), m.memory_tok);
    println!("   DEFERRED TOTAL           ~{:>6} tok", m.deferred);
    println!();
    println!("  ── A2 progressive disclosure ────────────────────────────────");
    println!("   naive  (all always-on upfront) ~{:>6} tok", m.naive_tok);
    println!("   on trigger (no body upfront)   ~{:>6} tok", m.upfront);
    println!("   SAVED upfront                  ~{:>6} tok   ({}%)", m.naive_tok - m.upfront, m.a2_saved_pct);
    println!();
    println!("  ── footprint reachable on trigger (files on disk) ───────────");
    println!("   CORE {} · SPECIALIST {} · on-demand {}", kb(core_fp), kb(spec_fp), kb(on_fp));
    println!();

    if m.a1_pass {
        ui::ok("A1 stable-prefix: force-load block byte-identical on rebuild (KV-cache safe)");
    } else {
        ui::err("A1 stable-prefix: block DIFFERS on rebuild — volatile content in the prefix");
    }
    if let Some(advice) = &m.recall_advice {
        ui::warn(advice);
    }
    ui::info(&format!(
        "scorecard: upfront ~{} tok · deferred ~{} tok · A2 saved {}% · A1 {}",
        m.upfront, m.deferred, m.a2_saved_pct, if m.a1_pass { "PASS" } else { "FAIL" }
    ));
    Ok(())
}

/// Summary metrics for the web dashboard (`/api/bench`). None if not inside a project.
pub(crate) fn bench_metrics(home: &Path) -> Option<BenchMetrics> {
    let root = detect_current_project_root()?;
    Some(measure(home, &root).0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project_with_state(tag: &str, state: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("ckit-bench-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("agents")).unwrap();
        std::fs::write(root.join("agents/STATE.md"), state).unwrap();
        root
    }

    #[test]
    fn recall_counts_only_the_two_sections_the_hook_injects() {
        let state = "# STATE\n\n## Goal\nship it\n\n## Current step\nabc\n\n## Next\n- one\n\n## Handoff\nlong tail that is never injected\n";
        let root = project_with_state("sections", state);
        // "## Current step\nabc\n\n##" + "\n\n" + "## Next\n- one\n\n##"
        assert_eq!(recall_chars(&root), RECALL_HEADER_CHARS + 23 + 2 + 17);
        assert!(recall_advice(recall_chars(&root)).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_state_head_past_the_cap_is_reported_as_cut() {
        let root = project_with_state("cut", &format!("## Current step\n{}\n\n## Next\n- x\n", "a".repeat(RECALL_CAP)));
        let full = recall_chars(&root);
        assert!(full > RECALL_CAP);
        assert!(recall_advice(full).unwrap().contains(&full.to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_project_without_state_sections_injects_nothing() {
        let root = project_with_state("empty", "# STATE\n\n## Goal\nnothing yet\n");
        assert_eq!(recall_chars(&root), 0);
        let _ = std::fs::remove_dir_all(&root);
    }
}

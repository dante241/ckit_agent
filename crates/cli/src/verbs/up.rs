// `ckit up` — update the ckit binary from a GitHub Release, update omp, then
// apply the release.
//
// Default: pull the latest tag. With `--to <tag>` pin a specific release
// for reproducibility / downgrade (e.g. `ckit up --to v0.6.10` to roll
// every machine to a known-stable baseline).
//
// After the binary swap it runs `<new binary> harness global`, so the bundled
// files embedded in the NEW binary (skills, APPEND_SYSTEM, omp extensions like
// gw-quota.ts, MCP) land in ~/.omp without a second command. It must spawn the
// new binary: this process still carries the OLD embedded assets.
//
// omp is updated in the same run (`omp update`): fixes shipped here often
// depend on the omp build. System pkgs (pacman/AUR) untouched — user runs
// `paru -Syu` on their own schedule.
//
// Verbs that start an omp session call `require_latest` first, so a machine
// behind the latest release cannot keep working on the old one.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;
use clap::Args as ClapArgs;

use crate::{ui, verbs::selfup};

/// Set on the re-exec after a required update, so the new binary runs the
/// command instead of checking again.
const UPDATED_ENV: &str = "CKIT_UPDATED";

#[derive(ClapArgs, Debug)]
#[command(
    after_help = indoc::indoc! {"
        EXAMPLES
          ckit up                       update ckit + omp to the latest release
          ckit up --to v0.6.10          pin/downgrade ckit to a specific tag
    "}
)]
pub struct Args {
    /// Pin to a specific release tag (e.g. `v0.6.10`). Default: latest.
    #[arg(long, value_name = "TAG")]
    pub to: Option<String>,
}

pub fn run(a: Args) -> Result<()> {
    ui::header("ckit up");
    update(a.to.as_deref())?;

    ui::header("next steps");
    ui::step("restart omp (quit, then `ckit .`) — a running session keeps the old omp, skills and extensions");
    ui::info("scope: `ckit up` updates ckit and omp. system pkgs → `paru -Syu`.");
    Ok(())
}

/// Before a verb starts an omp session: a machine behind the latest release
/// installs it (ckit, omp, managed files), then the new binary runs the same
/// command. A failed update only warns, so an unreachable GitHub locks nobody
/// out.
pub fn require_latest() {
    if std::env::var_os(UPDATED_ENV).is_some() {
        return;
    }
    let Some(tag) = selfup::required_update() else { return };
    ui::header(&format!("ckit {tag} is out — updating before the session starts"));
    match update(None) {
        Ok(Some(bin)) => reexec(&bin),
        Ok(None) => {}
        Err(e) => ui::warn(&format!("update failed: {e} — continuing on this version; run `ckit up`")),
    }
}

/// Swap the ckit binary (latest, or `to`), update omp, apply the new release's
/// managed files. Returns the new binary, `None` when ckit was already there.
fn update(to: Option<&str>) -> Result<Option<PathBuf>> {
    let installed = match to {
        Some(tag) => selfup::install_tag(tag),
        None => selfup::run_self_update(true),
    };
    // Before `harness global`, whose capability snapshot records the omp build;
    // and whatever happened to ckit, so omp is never left behind.
    update_omp();
    let Some(bin) = installed? else {
        ui::info("ckit already up to date");
        return Ok(None);
    };
    ui::ok("ckit binary updated");

    // Apply the new release's managed files (idempotent; byte-identical files
    // are skipped, user-owned files are never overwritten).
    ui::step("applying new release → ckit harness global");
    let applied = Command::new(&bin)
        .args(["harness", "global"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !applied {
        ui::warn("apply step failed — run it manually: `ckit harness global`");
    }
    // The service's program path is the swapped binary: a restart runs the new one
    // (a running Board step keeps going; the new dashboard adopts it).
    crate::verbs::service::restart_if_installed();
    Ok(Some(bin))
}

/// `omp update`. Its failure never fails the ckit update.
fn update_omp() {
    if which::which("omp").is_err() {
        ui::skip("omp", "not installed — `ckit setup` installs it");
        return;
    }
    ui::step("omp update");
    match Command::new("omp").arg("update").status() {
        Ok(s) if s.success() => ui::ok("omp is on its latest release"),
        _ => ui::warn("omp update failed — run `omp update` yourself"),
    }
}

/// Run this same command line on `bin`. Returns only when that failed.
fn reexec(bin: &Path) {
    let mut cmd = Command::new(bin);
    cmd.args(std::env::args_os().skip(1)).env(UPDATED_ENV, "1");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = cmd.exec();
        ui::warn(&format!("could not start the new binary ({err}) — continuing on this one"));
    }
    #[cfg(not(unix))]
    match cmd.status() {
        Ok(s) => std::process::exit(s.code().unwrap_or(1)),
        Err(err) => ui::warn(&format!("could not start the new binary ({err}) — continuing on this one")),
    }
}

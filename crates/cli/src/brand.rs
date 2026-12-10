//! Single source of truth for the CLI's identity. Edit the two literals below
//! (or set `SC_CMD` / `SC_NS` at build time) to rebrand the whole CLI in one
//! place — the invoked command name, help text, on-disk config/cache namespace,
//! AGENTS.md sentinels, and deployed-artifact filenames all follow from here.
//!
//! Sources and bundled assets are written in the default brand `ckit`, so the
//! default build deploys them byte-for-byte. The binary was called `8sync`
//! before; the `LEGACY_*` constants and `skill::deploy::migrate_namespace` are
//! the only places that still name it, to migrate machines set up by it. The
//! upstream identity `8-Sync-Dev` and the 8 Sync Dev product names (`8syncdev`)
//! are not the CLI brand and are never rebranded.
use std::borrow::Cow;
use std::path::{Path, PathBuf};

/// The invoked command name — clap `name`/`bin_name`, every help/EXAMPLES block,
/// terminal prose, error hints. Compile-time `&'static str` (clap needs it).
pub const CMD: &str = match option_env!("SC_CMD") {
    Some(v) => v,
    None => "ckit",
};

/// The on-disk namespace — `~/.config/<NS>`, `kitty/<NS>.conf`, AGENTS.md
/// `<NS>:skills` sentinels, and deployed artifact filenames (`<NS>-engine.ts`,
/// `<NS>-recall.ts`, `<NS>-harness-up` …). Kept beside `CMD` so a rename makes
/// the binary name and its persistent state paths agree from a single edit.
/// (`~/.cache/` uses a fixed `ckit` literal — see the note below.)
pub const NS: &str = match option_env!("SC_NS") {
    Some(v) => v,
    None => "ckit",
};

/// The brand the sources and bundled assets are written in; [`render`] maps it to `CMD`/`NS`.
const SOURCE: &str = "ckit";

/// The sentinels the earlier `8sync` binary wrote into AGENTS.md. Parsers accept
/// BOTH these and the current [`sentinel_begin`]/[`sentinel_end`] so an existing
/// project file migrates in place.
pub const LEGACY_SENTINEL_BEGIN: &str = "<!-- 8sync:skills:begin -->";
pub const LEGACY_SENTINEL_END: &str = "<!-- 8sync:skills:end -->";

/// The same managed-block marker as written by the earlier `8sync` binary.
/// Block parsers accept it so existing files are updated in place instead of
/// gaining a second block.
pub fn legacy_marker(marker: &str) -> String {
    marker.replace(SOURCE, "8sync")
}

/// `<home>/.config/<NS>` — the user-config namespace dir.
pub fn config_dir(home: &Path) -> PathBuf {
    home.join(".config").join(NS)
}

// NOTE: the `~/.cache/` namespace uses the fixed literal `ckit` (renamed from
// the old `8sync`). It is NOT derived from NS because the deployed engine `.ts`
// hard-codes `.cache/ckit/engine/` — Rust, the `.ts`, and rendered prose all
// share the one literal, so the engine ⇄ dashboard state coupling stays intact.
// `migrate_namespace` moves an existing `~/.cache/8sync` → `~/.cache/ckit`.

/// A deployed-artifact filename/stem: `<NS>-<suffix>` (e.g. `ns_file("engine.ts")`
/// → `ckit-engine.ts` by default). One definition so the deploy target and the
/// migration shim that removes the old name agree.
pub fn ns_file(suffix: &str) -> String {
    format!("{NS}-{suffix}")
}

/// AGENTS.md skills-block opening sentinel — shared by the writer (`skill::inject`)
/// and every parser (`audit`, `doctor`) so the marker is defined once.
pub fn sentinel_begin() -> String {
    format!("<!-- {NS}:skills:begin -->")
}

/// AGENTS.md skills-block closing sentinel — pair of [`sentinel_begin`].
pub fn sentinel_end() -> String {
    format!("<!-- {NS}:skills:end -->")
}

/// Rebrand command references inside DEPLOYED text/markdown prose (bundled skills,
/// APPEND_SYSTEM, AGENTS templates, command `.md`) so the deployed guidance speaks
/// the active command name. Identity (borrowed, zero-copy) on the default build.
///
/// Ordered, conservative staged replacement (order matters): `ckit-<w>` →
/// `<NS>-<w>` (filenames) · `ckit:` → `<NS>:` (sentinels) · `ckit/` → `<NS>/`
/// (paths) · `ckit.` → `<NS>.` (e.g. `ckit.conf`) · remaining bare `ckit` →
/// `<CMD>` (command tokens). Fixed identifiers that only look like the brand are
/// guarded: the bundled `ckit-cli` skill dir, the `.cache/ckit` literal (see the
/// note above) and the `ckit_agent` repository name in install URLs.
pub fn render(s: &str) -> Cow<'_, str> {
    if CMD == SOURCE && NS == SOURCE {
        return Cow::Borrowed(s);
    }
    // NUL never occurs in these text assets, so it cannot collide with real text.
    const GUARDS: [(&str, &str); 3] = [
        ("ckit-cli", "\u{0}cli\u{0}"),
        (".cache/ckit", "\u{0}cache\u{0}"),
        ("ckit_agent", "\u{0}repo\u{0}"),
    ];
    let mut out = s.to_string();
    for (id, guard) in GUARDS {
        out = out.replace(id, guard);
    }
    out = out
        .replace("ckit-", &format!("{NS}-"))
        .replace("ckit:", &format!("{NS}:"))
        .replace("ckit/", &format!("{NS}/"))
        .replace("ckit.", &format!("{NS}."))
        .replace("ckit", CMD);
    for (id, guard) in GUARDS {
        out = out.replace(guard, id);
    }
    Cow::Owned(out)
}

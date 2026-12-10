//! `ckit skill` — manage the skill library (list / add / gen).
//!
//! Deploying the bundled library, mirroring it into a project, force-load
//! injection, memory + CHANGELOG seeding live in `ckit harness init`
//! (see `verbs::harness`). This verb is the per-skill toolbox.
use anyhow::Result;
use clap::Args as ClapArgs;

use crate::{env_detect, ui};

pub(crate) mod add;
pub(crate) mod deploy;
pub(crate) mod discover;
pub(crate) mod gen;
pub(crate) mod index;
pub(crate) mod inject;
pub(crate) mod list;
pub(crate) mod meta;
pub(crate) mod pack;
pub(crate) mod spec;
pub(crate) mod update;

// Re-exports consumed by other verbs (here, harness).
pub(crate) use index::inject_subfolder_indexes;
pub(crate) use inject::inject_agents_md;

#[derive(ClapArgs, Debug)]
#[command(after_help = indoc::indoc! {"
    EXAMPLES
      ckit skill                                                list installed skills (global + project-local) with descriptions
      ckit skill list                                           same as above
      ckit skill help                                           explain the auto-inject flow and config paths
      ckit skill add https://github.com/addyosmani/agent-skills install a skill OR a whole skills/<name>/ collection
      ckit skill add gh:owner/repo                              same, short form
      ckit skill add path:/abs/path#better-name                 register a local dir (symlink), optionally renamed
      ckit skill add builtin:karpathy                           register a builtin skill (already shipped)
      ckit skill add pack:vtiger-php                             install a domain pack in this project (omp extension via .omp/settings.json)
      ckit skill gen 1 2                                        FUSE local skill #1 and #2 into one combined SKILL.md
      ckit skill gen karpathy-guidelines codegraph              same, but by name
      ckit skill update [name]                                  re-pull registered skills from their source (git/builtin/path); inside a project also refresh its pack
      ckit skill update vtiger-php --force                      refresh the pack, overwriting locally edited files (old copy kept as .bak)

    NOTE
      Deploy + force-load + memory + CHANGELOG → `ckit harness init`
      (the old `ckit skill sync` was renamed to `ckit harness init`).

    SPEC
      Each skill is a directory containing `SKILL.md` at its root (Anthropic Agent
      Skills open standard). YAML frontmatter MUST set `name:` and `description:`.
      A collection repo (`skills/<name>/SKILL.md`) installs every sub-skill.

    FILES
      ~/.config/ckit/skills.toml      skill registry (editable TOML)
      ~/.omp/skills/                   global skill directories (one per skill)
      ~/.omp/agent/APPEND_SYSTEM.md    always-on rules appended to every omp system prompt
      <project>/.omp/skills/            project-local skills (referenced from AGENTS.md)
"})]
pub struct Args {
    /// Sub-action: list (default) | help | add <spec> | gen <id> <id> … | update [name]
    pub sub: Option<String>,
    /// Arguments for the sub-action.
    /// - `add`: source spec (one)
    /// - `gen`: 2+ skill IDs (1-based index from local list, OR skill name)
    #[arg(trailing_var_arg = true)]
    pub args: Vec<String>,
}

pub fn run(a: Args) -> Result<()> {
    let env = env_detect::Env::detect()?;
    let skills_toml = crate::brand::config_dir(&env.home).join("skills.toml");
    match a.sub.as_deref() {
        None | Some("list") => list::list_skills(&env, &skills_toml),
        Some("help") => list::print_help(&env, &skills_toml),
        Some("add") => {
            let force = a.args.iter().any(|s| s == "--force" || s == "-f");
            let global = a.args.iter().any(|s| s == "--global" || s == "-g");
            let spec = a.args.iter().find(|s| !s.starts_with('-')).map(|s| s.as_str());
            add::add_skill(&env, &skills_toml, spec, force, global)
        }
        Some("gen") => gen::gen_skill(&env, &a.args),
        Some("update") => {
            let force = a.args.iter().any(|s| s == "--force" || s == "-f");
            let name = a.args.iter().find(|s| !s.starts_with('-')).map(|s| s.as_str());
            update::update_skills(&env, &skills_toml, name, Some(force))
        }
        Some(other) => {
            if other == "sync" {
                ui::warn("`ckit skill sync` đã đổi tên → chạy `ckit harness init`.");
            } else {
                ui::warn(&format!("unknown subcommand: {}", other));
            }
            ui::info("try: ckit skill help  (hoặc: ckit harness init)");
            Ok(())
        }
    }
}

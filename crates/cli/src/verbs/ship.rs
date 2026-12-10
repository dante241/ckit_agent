use anyhow::Result;
use clap::Args as ClapArgs;
use std::process::Command;
use crate::ui;

#[derive(ClapArgs, Debug)]
#[command(after_help = indoc::indoc! {"
    EXAMPLES
      ckit ship                          stage all, auto-generated commit message, push, open PR
      ckit ship \"feat: dark mode\"        commit with message, push, open PR
      ckit ship \"fix(auth): token expiry off-by-one\"
      ckit ship --no-pr                  commit + push, but do NOT open a PR
      ckit ship --draft \"wip: refactor\"  open a draft PR (review-ready later)

    REQUIREMENTS
      · git must be configured (`git config --global user.email/name`).
      · `gh` (github-cli) must be installed and logged in: `gh auth login`.
      · current directory must be a git repo with a remote.
"})]
pub struct Args {
    /// Commit message. Auto-generated as `chore: ckit ship` if omitted.
    pub message: Option<String>,
    /// Skip opening a pull request (commit + push only).
    #[arg(long)]
    pub no_pr: bool,
    /// Open the PR as a draft.
    #[arg(long)]
    pub draft: bool,
}

pub fn run(a: Args) -> Result<()> {
    ui::header("ckit ship");
    Command::new("git").args(["add", "-A"]).status()?;
    let msg = a.message.unwrap_or_else(|| "chore: ckit ship".to_string());
    Command::new("git").args(["commit", "-m", &msg]).status()?;
    Command::new("git").args(["push"]).status()?;
    if !a.no_pr && which::which("gh").is_ok() {
        let mut args = vec!["pr", "create", "--fill"];
        if a.draft { args.push("--draft"); }
        Command::new("gh").args(&args).status()?;
    }
    Ok(())
}

use owo_colors::OwoColorize;

pub fn print_cheatsheet() {
    println!(
        "{}",
        crate::brand::render("ckit — vibe coding harness for CachyOS + omp").bold().cyan()
    );
    println!("{}", "Single Rust binary. Embeds configs, profiles, skills. Every verb is idempotent.".dimmed());
    println!("{}\n", "Run any verb with `-h` for detailed help and examples.".dimmed());
    println!("{}", "AI TEAM — START HERE (the harness + the /auto engine)".bold().green());
    rows(&[
        ("ckit harness",                  "ONE command: skills + memory loop + /auto + MCP (codegraph). Run in any project."),
        ("ckit harness up --timer 30m",   "run the team loop in the background (periodic refresh + work)"),
        ("ckit harness audit|bench|eval", "doc-hygiene · token budget · loop-quality probe"),
        ("ckit harness web",              "local dashboard (axum+Vite): skills/memory/engines/readiness/team"),
        ("ckit service install",          "run the Board dashboard in the background (login start, auto-restart; restarts keep running steps)"),
    ]);
    println!("  {}", crate::brand::render("Inside omp (after `ckit .`) — drive the autonomous engine:").dimmed());
    rows(&[
        ("/auto <goal>",  "research → plan → slices → tasks → verify each → QA/closeout → done"),
        ("/auto status",  "report progress from the saved plan"),
        ("/auto resume",  "continue the saved plan, unattended to Definition-of-Done"),
    ]);
    println!();


    println!("{}", "FIRST TIME (new machine)".bold().green());
    println!("  {}", "1. clone + bootstrap — installs rustup if missing, builds binary into ~/.local/bin".dimmed());
    println!("     {}", "git clone https://github.com/dante241/ckit_agent && cd ckit_agent && bash scripts/bootstrap.sh".cyan());
    println!("  {}", "2. install harness + pick personal profiles (asks y/N for each)".dimmed());
    println!("     {}", crate::brand::render("ckit setup").cyan());
    println!("  {}", crate::brand::render("3. log in to GitHub (so `ckit ship` can open PRs)").dimmed());
    println!("     {}", "gh auth login".cyan());
    println!("  {}", "4. verify".dimmed());
    println!("     {}\n", crate::brand::render("ckit doctor").cyan());

    println!("{}", "DAILY VIBE LOOP (inside a project)".bold().yellow());
    rows(&[
        ("ckit .",                "seed agents/* (PROJECT, KNOWLEDGE, DECISIONS, …) + run `omp --continue`"),
        ("ckit ai \"<prompt>\"",  "one-shot AI prompt (resume last chat if no prompt)"),
        ("ckit find <kw>",        "rg over code (or fd over filenames) → fzf preview → open at file:line"),
        ("ckit note \"<msg>\"",   "append timestamped line to agents/NOTES.md"),
        ("ckit run dev|build|test|fmt|lint", "project runner via per-stack recipe"),
        ("ckit ship \"<msg>\"",   "git add -A + commit + push + `gh pr create` in one shot"),
        ("ckit review <n> [--post]", "AI review of PR/MR n (gh/glab); `review init` = auto-review in CI"),
        ("ckit feynman auth-omp", "reuse omp's Claude OAuth + keys in Feynman (Pi research agent)"),
    ]);
    println!("  {}", crate::brand::render("→ each project gets an AGENTS.md (managed) + agents/ folder (memory) on first `ckit .`").dimmed());

    println!("\n{}", "BLUETOOTH (bluez)".bold().yellow());
    rows(&[
        ("ckit bt",         "status: rfkill / service / controller power / paired"),
        ("ckit bt on|off",  "unblock + enable + power on  /  power off + stop service"),
        ("ckit bt fix",     "troubleshoot a dead adapter (rfkill, btusb reload, restart, power on)"),
        ("ckit bt restart", "restart bluetooth.service + power on"),
    ]);
    println!("  {}", crate::brand::render("→ requires `bluetooth` profile applied (ckit setup --profile bluetooth)").dimmed());

    println!("\n{}", "CLEAN / OPTIMIZE".bold().yellow());
    rows(&[
        ("ckit clean",          "reclaim disk (pacman/AUR/journal/tmp/thumbnails) + CPU/GPU/RAM report"),
        ("ckit clean --deep",   "+ orphan pkgs + build caches (go-build/tsc/node-gyp) — NOT models/playwright"),
        ("ckit clean --ram",    "also drop pagecache (light, cosmetic)"),
        ("ckit clean --gpu",    "NVIDIA persistence mode + GPU summary"),
        ("ckit clean --watch",  "loop forever, clean every 1h (or --watch <secs>)"),
        ("ckit clean --timer 1h", "install a systemd user timer (--timer off to remove)"),
    ]);
    println!("  {}", "→ governor is reported, NOT changed (amd-pstate powersave = efficient dynamic mode)".dimmed());

    println!("\n{}", "TERMINAL (kitty palette + wallpaper)".bold().yellow());
    rows(&[
        ("ckit theme",            "list color palettes (★ = active, curated for wallpaper-overlay readability)"),
        ("ckit theme set <name>", "switch palette + reload kitty live (tokyo-night · catppuccin-mocha · gruvbox-dark · nord · rose-pine · dracula)"),
        ("ckit theme show <name>", "preview a palette without applying"),
        ("ckit bg",               "show the current wallpaper (rendered inline in kitty via kitten icat)"),
        ("ckit bg set <file>",    "swap wallpaper live (rewrites ckit.conf + reloads kitty); no arg → fzf picker"),
        ("ckit bg list",          "browse the collection with a live image preview (fzf) → pick → set"),
        ("ckit bg add <url>",     "download a wallpaper into the collection (-s to also set)"),
        ("ckit bg search <q>",   "search wallhaven.cc (no API key) → fzf + live preview → set"),
    ]);
    println!("  {}", "→ palettes = color fragments; wallpaper swaps the kitty background_image. Both reload via SIGUSR1 (instant)".dimmed());

    println!("\n{}", "PROFILES (opt-in personal customization, idempotent)".bold().yellow());
    rows(&[
        ("ckit setup --yall",           "install harness + `alexdev` bundle, no prompts"),
        ("ckit setup --no-profile",     "install harness only, skip the y/N profile stage"),
        ("ckit setup --profile <name>", "install harness + apply ONE profile non-interactively"),
        ("ckit setup --dry-run",        "print the full plan, change nothing (combine with any flag)"),
        ("ckit setup profile list",     "show every available profile (✓ = applied)"),
        ("ckit setup profile show <n>", "show resolved packages + services + post-install of a profile"),
        ("ckit setup profile apply <n>", "(re-)apply one profile idempotently"),
    ]);
    println!("  {}", "Built-in profiles (in priority order of independence):".dimmed());
    println!("  {}", "  vietnamese · hardware-cooling · hardware-lianli · displaylink · apps-personal · warp".dimmed());
    println!("  {}", "  nvidia (auto-detect: Blackwell→Turing→open-dkms; Maxwell/Pascal→dkms)".dimmed());
    println!("  {}", "  alexdev (bundle: nvidia driver + all personal profiles)".dimmed());
    println!("  {}", crate::brand::render("Override any built-in: drop a TOML into ~/.config/ckit/profiles/<name>.toml").dimmed());

    println!("\n{}", "SECURITY (VPN + firewall)".bold().yellow());
    rows(&[
        ("ckit sec",          "show WARP and ufw status"),
        ("ckit sec on|off",   "enable/disable BOTH WARP and ufw"),
        ("ckit sec toggle",   "flip both based on current state"),
        ("ckit sec warp on|off|status", "control WARP only"),
        ("ckit sec ufw  on|off|status", "control ufw only"),
    ]);
    println!("  {}", crate::brand::render("→ requires `warp` profile applied (ckit setup --profile warp) for WARP control").dimmed());

    println!("\n{}", "AI TOOLING (cheap visual context for omp)".bold().yellow());
    rows(&[
        ("ckit shot <url|file>", "render web page or HTML file → PNG (saves tokens vs dumping text)"),
        ("ckit diff-img [ref]",  "render `git diff` → PNG"),
        ("ckit pdf-img <file>",  "render PDF pages → PNG"),
        ("ckit skill",           "list ~/.omp/skills/ + project .omp/skills/"),
        ("ckit skill add <url>", "clone a skill repo into both global + project skill dirs, update AGENTS.md"),
        ("ckit skill update",    "re-pull registered skills from their source (git/builtin/path)"),
    ]);

    println!("\n{}", "LIFECYCLE".bold().yellow());
    rows(&[
        ("ckit up",      "update ckit + omp (`ckit .`/`new`/`ai` do it themselves when behind; system pkgs: `paru -Syu`)"),
        ("ckit doctor",  "health check: tools, configs, VPN/firewall, applied profiles, overlay status"),
        ("ckit flow",    "same content as this page, ordered by workflow step"),
        ("ckit help",    "show this page (alias of `ckit` with no args)"),
    ]);

    println!("\n{}", "WHERE THINGS LIVE".bold().yellow());
    println!("  {:<38}  {}", crate::brand::render("~/.local/bin/ckit").cyan(),                 "the binary itself");
    println!("  {:<38}  {}", crate::brand::render("~/.config/ckit/{global,skills}.toml").cyan(), crate::brand::render("ckit own config (idempotent install)"));
    println!("  {:<38}  {}", crate::brand::render("~/.config/ckit/profile.toml").cyan(),       "state: which profiles are applied");
    println!("  {:<38}  {}", crate::brand::render("~/.config/ckit/profiles/*.toml").cyan(),    "user-defined / overriding profiles");
    println!("  {:<38}  {}", "~/.omp/skills/{name}/SKILL.md".cyan(),      "global omp skills (always-on)");
    println!("  {:<38}  {}", "~/.omp/agent/APPEND_SYSTEM.md".cyan(),  crate::brand::render("always-on rules → every omp system prompt (regenerated by `ckit harness`)"));
    println!("  {:<38}  {}", "<repo>/AGENTS.md".cyan(),                   "project entry point — every AI reads this first");
    println!("  {:<38}  {}", "<repo>/agents/{PROJECT,STATE,…}.md".cyan(), "per-project memory (committed, shared with team)");
    println!("  {:<38}  {}", "<repo>/.omp/skills/<name>/".cyan(),       "per-project skills (explicit `skill add`, if any)");

    println!("\n{}", "TIPS".bold().yellow());
    println!("  · Every verb has {} and {} with EXAMPLES.", "-h".bold().green(), "--help".bold().green());
    println!("  · Stuck? run {} to verify, or {} for a workflow walkthrough.", crate::brand::render("ckit doctor").cyan(), crate::brand::render("ckit flow").cyan());
    println!("  · Inspect before installing: any setup flag combines with {}.", "--dry-run".bold().green());
    println!("  · Repo: {}", "https://github.com/dante241/ckit_agent".cyan().underline());
}

fn rows(items: &[(&str, &str)]) {
    let w = items.iter().map(|(k, _)| crate::brand::render(k).len()).max().unwrap_or(8).min(38);
    for (k, v) in items {
        println!("  {:<width$}  {}", crate::brand::render(k).cyan().bold(), crate::brand::render(v), width = w);
    }
}

use anyhow::Result;
use owo_colors::OwoColorize;

pub fn run() -> Result<()> {
    println!("{}\n", crate::brand::render("ckit flow — commands in the order you'll actually use them").bold().cyan());

    section("1. FIRST-TIME INSTALL (new machine)", &[
        ("curl -fsSL https://raw.githubusercontent.com/dante241/ckit_agent/main/install.sh | sh", "download the prebuilt binary into ~/.local/bin (no git/rust needed)"),
        ("ckit setup", "harness (gh + omp + skills + PATH bootstrap) then curated y/N menu (community profiles)"),
        ("# or  ckit setup --community", "unattended: dev-stack + bluetooth"),
        ("# or  ckit setup --profile dev-stack", "just dev-stack (Docker + Node/Bun + Encore)"),
        ("gh auth login", "log into GitHub (required by `ckit ship`)"),
        ("ckit doctor", "verify everything is in place"),
    ]);

    section("1b. AI TEAM — harness + /auto (the autonomous engine)", &[
        ("ckit harness", "(bare) ONE idempotent command: skills + memory loop + /auto + MCP (codegraph)"),
        ("ckit . then /auto <goal>", "in omp: research → plan → slices/tasks → verify each → QA/closeout → done"),
        ("/auto status | resume", "report · continue the saved plan to Definition-of-Done"),
        ("ckit harness audit|bench|eval", "doc-hygiene · token budget · loop-quality probe"),
        ("ckit harness web",              "(bare) local dashboard — Board (AI delivery pipeline: you ↔ Leader → BA → Dev → Tester) + skills/memory/engines"),
        ("ckit feature new <slug>",       "large multi-phase scope (GSD): planning tree + AC gates; then /feature plan|go|ship in omp"),
    ]);

    section("2. VIBE LOOP — open a project, code with AI, ship a PR", &[
        ("cd ~/code/my-app", ""),
        ("ckit .", "seed agents/* memory + run `omp --continue` (omp manages its own session)"),
        ("ckit ai \"explain this codebase\"", "AI reads AGENTS.md + agents/* automatically for memory"),
        ("ckit ai \"add login form with email + password\"", "vibe code — omp edits files directly"),
        ("ckit run dev", "start the dev server"),
        ("ckit shot http://localhost:3000/login", "screenshot the UI so omp can review it visually (cheap on tokens)"),
        ("ckit ai \"fix the z-index on the header\"", "iterate"),
        ("ckit find \"useAuth\"", "search the codebase (rg + fzf preview), pick a match to open at file:line"),
        ("ckit note --tag idea \"switch to zustand for global state\"", "save a thought without breaking flow"),
        ("ckit ship \"feat: login form\"", "git add -A + commit + push + open a GitHub PR"),
    ]);

    section("3. RESUME later (next day, after reboot)", &[
        ("cd ~/code/my-app", ""),
        ("ckit .", "omp re-reads AGENTS.md + agents/* and picks up where you left off"),
    ]);

    section("4. BLUETOOTH (bluez)", &[
        ("ckit bt",         "status: rfkill / service / controller power / paired"),
        ("ckit bt on",      "unblock rfkill + enable service + power on"),
        ("ckit bt fix",     "troubleshoot a dead adapter (unblock + reload btusb + restart + power on)"),
        ("ckit bt restart", "restart bluetooth.service + power on"),
    ]);

    section("5. SECURITY (VPN + firewall)", &[
        ("ckit sec",                   "show current status of WARP and ufw"),
        ("ckit sec on",                "enable WARP VPN + ufw firewall (going to a cafe)"),
        ("ckit sec off",               "disable both (back home)"),
        ("ckit sec toggle",            "flip both based on their current state"),
        ("ckit sec warp on",           "control WARP only"),
        ("ckit sec ufw status",        "show ufw status only"),
    ]);

    section("6. MAINTENANCE", &[
        ("ckit up",                       "update ckit + omp (`ckit .`/`new`/`ai` do it themselves when behind; no `paru -Syu`)"),
        ("ckit clean",                    "reclaim disk + tidy caches + CPU/GPU/RAM report (--deep/--timer 1h)"),
        ("ckit doctor",                   "full health check"),
        ("ckit skill",                    "list installed skills + project-local skills"),
        ("ckit skill add <url>",          "clone a skill repo into ~/.omp/skills/ and project .omp/skills/"),
        ("ckit harness",                  "(bare) refresh skills + memory + /gs + MCP + reindex"),
        ("ckit setup profile list",       "show all profiles and which are applied"),
        ("ckit setup profile show warp",  "show resolved content of a profile"),
        ("ckit setup profile apply warp", "(re-)apply a profile idempotently"),
    ]);

    section("7. TERMINAL (kitty palette + wallpaper)", &[
        ("ckit theme",            "list color palettes (★ = active)"),
        ("ckit theme set dracula", "switch palette + reload kitty live (tokyo-night · catppuccin-mocha · gruvbox-dark · nord · rose-pine · dracula)"),
        ("ckit bg",               "show the current wallpaper (rendered inline in kitty)"),
        ("ckit bg set <file>",    "swap wallpaper live; no arg → fzf picker with live image preview"),
        ("ckit bg add <url>",     "download a wallpaper into the collection (-s to also set)"),
        ("ckit bg search \"dark anime\"", "search wallhaven.cc (no key) → fzf live preview → set"),
    ]);

    println!("Every verb supports {} and {} for detailed help.", "-h".bold().green(), "--help".bold().green());
    println!("Show this page anytime: {} or {}.", crate::brand::render("ckit flow").bold().cyan(), crate::brand::render("ckit").bold().cyan());
    Ok(())
}

fn section(title: &str, rows: &[(&str, &str)]) {
    println!("{}", crate::brand::render(title).bold().yellow());
    let w = rows.iter().map(|(k, _)| crate::brand::render(k).len()).max().unwrap_or(20).min(45);
    for (cmd, desc) in rows {
        if desc.is_empty() {
            println!("  {}", crate::brand::render(cmd).cyan());
        } else {
            println!("  {:<w$}  {}", crate::brand::render(cmd).cyan(), crate::brand::render(desc).dimmed(), w = w);
        }
    }
    println!();
}

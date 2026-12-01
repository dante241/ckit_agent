//! `8sync harness mcp` — switch the optional MCP servers on or off.
use anyhow::{bail, Result};

use crate::verbs::skill::deploy;
use crate::{env_detect, ui};

/// Bare: list the optional servers and their state. `<name> on|off`: switch one
/// and apply it to omp's `mcp.json` at once.
pub fn harness_mcp(env: &env_detect::Env, args: &[String]) -> Result<()> {
    let usage = format!("usage: 8sync harness mcp <{}> <on|off>", deploy::OPTIONAL_MCPS.join("|"));
    let usage = crate::brand::render(&usage).to_string();
    let (name, on) = match args {
        [] => {
            for name in deploy::OPTIONAL_MCPS {
                let state = if deploy::mcp_opted_out(&env.home, name) {
                    "off (in disabledServers of ~/.omp/agent/mcp.json)"
                } else if deploy::mcp_opted_in(&env.home, name) {
                    "on"
                } else {
                    "off (default)"
                };
                ui::info(&format!("{name}: {state}"));
            }
            ui::info(&usage);
            return Ok(());
        }
        [name, state] if deploy::OPTIONAL_MCPS.contains(&name.as_str()) => match state.as_str() {
            "on" => (name.as_str(), true),
            "off" => (name.as_str(), false),
            _ => bail!("{usage}"),
        },
        _ => bail!("{usage}"),
    };
    if on && deploy::mcp_opted_out(&env.home, name) {
        bail!("{name} is in disabledServers of ~/.omp/agent/mcp.json — remove it there first");
    }
    deploy::set_mcp_opted_in(&env.home, name, on)?;
    if name == "serena" {
        deploy::ensure_serena_mcp(env)?;
    } else {
        deploy::ensure_codebase_memory_mcp(env)?;
    }
    ui::info("takes effect on the next omp session");
    Ok(())
}

//! The agent programs one run needs.
use crate::{
    claude::Claude,
    codex::Codex,
    locate,
    opencode::OpenCode,
    stage::{Agents, Cli},
};
use anyhow::{bail, Result};
use std::time::Duration;

#[derive(Default)]
pub struct Clis {
    pub claude: Option<Claude>,
    pub opencode: Option<OpenCode>,
    pub codex: Option<Codex>,
}

impl Clis {
    /// Finds the CLIs that `agents` use, and checks the sign-ins that can be checked.
    /// One that no stage uses does not have to be installed.
    pub fn connect(agents: &Agents, timeout: Duration) -> Result<Self> {
        let uses = |cli| agents.each().iter().any(|agent| agent.cli == cli);
        let mut clis = Clis::default();
        if uses(Cli::Claude) {
            let claude = Claude {
                binary: locate::claude()?,
                timeout,
            };
            if !claude.signed_in()? {
                bail!("Claude Code is not signed in. Run `claude auth login` first.");
            }
            clis.claude = Some(claude);
        }
        if uses(Cli::OpenCode) {
            clis.opencode = Some(OpenCode {
                binary: locate::opencode()?,
                timeout,
            });
        }
        if uses(Cli::Codex) {
            let codex = Codex {
                binary: locate::codex()?,
                timeout,
            };
            if !codex.signed_in()? {
                bail!("Codex is not signed in. Run `codex login` first.");
            }
            clis.codex = Some(codex);
        }
        Ok(clis)
    }
}

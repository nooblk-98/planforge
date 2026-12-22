//! Whether each agent is installed and signed in, and which models it offers.
//! Everything here asks the CLI itself. No credential file is read.
use crate::{claude::Claude, codex::Codex, locate, opencode::OpenCode, stage::Cli};
use anyhow::Result;
use serde::Serialize;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub cli: Cli,
    pub installed: bool,
    pub connected: bool,
    /// The plan or provider it is signed in with, or what to do about it.
    pub detail: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub detail: String,
    /// The reasoning efforts it can run at, weakest first. Empty when it has no choice.
    pub efforts: Vec<String>,
}

/// Puts the levels the CLIs name in order, keeping any new name at the end.
pub(crate) fn sorted_efforts(mut efforts: Vec<String>) -> Vec<String> {
    const ORDER: [&str; 8] = [
        "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
    ];
    efforts.sort_by_key(|e| ORDER.iter().position(|o| o == e).unwrap_or(ORDER.len()));
    efforts
}

pub fn status(cli: Cli) -> Status {
    let found = match cli {
        Cli::Claude => locate::claude(),
        Cli::OpenCode => locate::opencode(),
        Cli::Codex => locate::codex(),
    };
    let mut status = Status {
        cli,
        installed: false,
        connected: false,
        detail: "Not installed".into(),
        version: None,
    };
    let Ok(binary) = found else {
        return status;
    };
    status.installed = true;
    let timeout = TIMEOUT;
    let checked = match cli {
        Cli::Claude => {
            let claude = Claude { binary, timeout };
            status.version = claude.version().ok();
            claude.account()
        }
        Cli::OpenCode => {
            let opencode = OpenCode { binary, timeout };
            status.version = opencode.version().ok();
            opencode.account()
        }
        Cli::Codex => {
            let codex = Codex { binary, timeout };
            status.version = codex.version().ok();
            codex.account()
        }
    };
    match checked {
        Ok(Some(account)) => {
            status.connected = true;
            status.detail = account;
        }
        Ok(None) => {
            let command = match cli {
                Cli::Claude => "claude auth login",
                Cli::OpenCode => "opencode auth login",
                Cli::Codex => "codex login",
            };
            status.detail = format!("Not signed in. Run `{command}` in a terminal.");
        }
        Err(error) => status.detail = format!("{error:#}"),
    }
    status
}

/// The models the installed CLI says it offers.
pub fn models(cli: Cli) -> Result<Vec<Model>> {
    let timeout = TIMEOUT;
    match cli {
        Cli::Claude => Claude {
            binary: locate::claude()?,
            timeout,
        }
        .models(),
        Cli::OpenCode => OpenCode {
            binary: locate::opencode()?,
            timeout,
        }
        .models(),
        Cli::Codex => Codex {
            binary: locate::codex()?,
            timeout,
        }
        .models(),
    }
}

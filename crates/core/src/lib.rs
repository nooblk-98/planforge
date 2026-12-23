//! Engine behind XForge: Claude plans and reviews, OpenCode writes the code.
//! No UI code belongs here, so the CLI and the desktop app can share it.
pub mod account;
pub mod activity;
pub mod claude;
pub mod clis;
pub mod codex;
pub mod context;
pub mod git;
pub mod limits;
pub mod locate;
pub mod memory;
pub mod opencode;
pub mod pipeline;
pub mod process;
pub mod publish;
pub mod records;
pub mod run;
pub mod skills;
pub mod stage;
pub mod update;
pub mod usage;

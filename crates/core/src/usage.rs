//! What each agent spent, so runs can be compared.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub calls: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    /// The CLI's own estimate. On a subscription this is not what you are billed.
    pub cost_usd: f64,
}

/// Running totals for one `Pipeline`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    pub claude: Usage,
    pub opencode: Usage,
    pub codex: Usage,
}

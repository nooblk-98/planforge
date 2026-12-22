//! Asks OpenCode how much of a Go plan is used. Only after the user allows it, and the
//! key goes to opencode.ai and nowhere else.
use anyhow::{bail, Context, Result};
use planforge_core::{limits, opencode};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};

/// The documented address, then the one earlier releases used.
const ADDRESSES: [&str; 2] = [
    "https://opencode.ai/inference/go/v1/usage",
    "https://opencode.ai/zen/go/v1/usage",
];

pub fn read() -> Result<Vec<limits::Window>> {
    let key = opencode::go_key().context(
        "No OpenCode Go key found. Run `opencode auth login`, choose OpenCode Go, then check again.",
    )?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .https_only(true)
        // A redirect could take the key somewhere else.
        .max_redirects(0)
        .http_status_as_error(false)
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    for address in ADDRESSES {
        let mut response = agent
            .get(address)
            .header("User-Agent", "PlanForge")
            .header("Authorization", &format!("Bearer {key}"))
            .call()
            .context("Could not reach opencode.ai")?;
        match response.status().as_u16() {
            200 => {
                let body = response.body_mut().with_config().limit(100_000);
                return limits::from_go(&serde_json::from_slice(&body.read_to_vec()?)?);
            }
            401 => bail!("OpenCode did not accept the key. Run `opencode auth login` again."),
            403 => bail!("This OpenCode key has no active Go subscription."),
            404 => continue,
            status => bail!("OpenCode could not report usage (HTTP {status})."),
        }
    }
    bail!("OpenCode no longer reports usage at the address PlanForge knows.")
}

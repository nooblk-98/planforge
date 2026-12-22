//! Checks GitHub for a newer release and installs it when the user asks.
use anyhow::{bail, Context, Result};
use planforge_core::update::{self, Update, REPOSITORY};
use sha2::{Digest, Sha256};
use std::fs;
use std::process::Command;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};

const MAX_DOWNLOAD: u64 = 200 * 1024 * 1024;

fn get(url: &str) -> Result<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(600)))
        .https_only(true)
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    // GitHub requires a User-Agent. It says nothing about the user.
    let mut response = agent.get(url).header("User-Agent", "PlanForge").call()?;
    Ok(response
        .body_mut()
        .with_config()
        .limit(MAX_DOWNLOAD)
        .read_to_vec()?)
}

pub fn check() -> Result<Option<Update>> {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=20");
    let releases = serde_json::from_slice(&get(&url).context("could not check for updates")?)?;
    Ok(update::newer(&releases, env!("CARGO_PKG_VERSION")))
}

/// Downloads the installer, compares it with the release's checksum and starts it.
pub fn install(found: &Update) -> Result<()> {
    if !cfg!(windows) {
        bail!("Updating from the app works on Windows only.");
    }
    let sums = String::from_utf8(get(&found.checksums_url)?)?;
    let expected = update::checksum(&sums, &found.installer)
        .context("the release has no checksum for its installer")?;
    let bytes = get(&found.installer_url)?;
    let actual: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if actual != expected {
        bail!("the downloaded installer does not match its checksum, so it was not run");
    }
    let dir = std::env::temp_dir().join("planforge-update");
    fs::create_dir_all(&dir)?;
    // A fixed name: the one from the release must not choose where this is written.
    let path = dir.join("PlanForge-setup.exe");
    fs::write(&path, bytes)?;
    Command::new(path)
        .spawn()
        .context("could not start the installer")?;
    Ok(())
}

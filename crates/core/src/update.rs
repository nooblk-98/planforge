//! Reads GitHub's list of releases to tell whether a newer PlanForge exists. No network here.
use serde::Serialize;
use serde_json::Value;

pub const REPOSITORY: &str = "nooblk-98/planforge";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Update {
    pub version: String,
    /// The notes of every release newer than the installed one, newest first.
    pub changelog: String,
    pub installer: String,
    pub installer_url: String,
    pub checksums_url: String,
}

/// The newest release above `current` that has an installer and checksums.
/// `releases` is the answer of `GET /repos/{REPOSITORY}/releases`.
pub fn newer(releases: &Value, current: &str) -> Option<Update> {
    let current = version(current)?;
    let mut found: Vec<([u64; 3], &Value)> = releases
        .as_array()?
        .iter()
        .filter(|r| r["draft"] != true && r["prerelease"] != true)
        .filter_map(|r| Some((version(r["tag_name"].as_str()?)?, r)))
        .filter(|(v, _)| *v > current)
        .collect();
    found.sort_by_key(|(v, _)| std::cmp::Reverse(*v));
    let changelog = found
        .iter()
        .map(|(_, r)| {
            let tag = r["tag_name"].as_str().unwrap_or_default();
            format!("{tag}\n{}", r["body"].as_str().unwrap_or_default().trim())
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    let (newest, release) = found.first()?;
    let asset = |wanted: &dyn Fn(&str) -> bool| {
        release["assets"].as_array()?.iter().find_map(|a| {
            let name = a["name"].as_str()?;
            let url = a["browser_download_url"].as_str()?;
            // Only files of this repository's releases are ever downloaded.
            let ours = format!("https://github.com/{REPOSITORY}/releases/download/");
            (wanted(name) && url.starts_with(&ours)).then(|| (name.to_owned(), url.to_owned()))
        })
    };
    let (installer, installer_url) = asset(&|n| n.ends_with("-setup.exe"))?;
    let (_, checksums_url) = asset(&|n| n == "SHA256SUMS.txt")?;
    Some(Update {
        version: newest.map(|n| n.to_string()).join("."),
        changelog,
        installer,
        installer_url,
        checksums_url,
    })
}

/// The expected hash of `file` in `sha256sum` output.
pub fn checksum(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.split_once(char::is_whitespace)?;
        (name.trim().trim_start_matches('*') == file && hash.len() == 64)
            .then(|| hash.to_ascii_lowercase())
    })
}

fn version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.trim_start_matches('v').split('.').map(str::parse);
    let version = [
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    ];
    parts.next().is_none().then_some(version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag: &str, host: &str) -> Value {
        let url = |n: &str| format!("https://{host}/{REPOSITORY}/releases/download/{tag}/{n}");
        json!({"tag_name": tag, "body": format!("notes for {tag}"), "assets": [
            {"name": "PlanForge-setup.exe", "browser_download_url": url("PlanForge-setup.exe")},
            {"name": "SHA256SUMS.txt", "browser_download_url": url("SHA256SUMS.txt")},
        ]})
    }

    #[test]
    fn offers_the_newest_release_with_all_missed_notes() {
        let releases = json!([
            release("v0.4.0", "github.com"),
            release("v0.10.0", "github.com"),
            release("v0.3.0", "github.com"),
        ]);
        let update = newer(&releases, "0.3.0").unwrap();
        assert_eq!(update.version, "0.10.0");
        assert_eq!(
            update.changelog,
            "v0.10.0\nnotes for v0.10.0\n\nv0.4.0\nnotes for v0.4.0"
        );
        assert_eq!(newer(&releases, "0.10.0"), None);
    }

    #[test]
    fn ignores_files_from_anywhere_else() {
        let releases = json!([release("v9.0.0", "example.com")]);
        assert_eq!(newer(&releases, "0.3.0"), None);
    }

    #[test]
    fn finds_the_checksum_of_one_file() {
        let hash = "A".repeat(64);
        let sums = format!("{hash} *app.exe\n{}  other.zip\n", "b".repeat(64));
        assert_eq!(checksum(&sums, "app.exe"), Some("a".repeat(64)));
        assert_eq!(checksum(&sums, "missing"), None);
    }
}

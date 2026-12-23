//! The record each run leaves in its project's memory, and files that survive a crash.
use anyhow::{Context, Result};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// Where the run on `branch` is recorded, and its id. `project` is the memory folder.
pub fn file(project: &Path, branch: &str) -> Result<(PathBuf, String)> {
    let id = branch
        .strip_prefix("planforge/")
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
        .context("That is not an XForge run.")?;
    Ok((
        project.join("runs").join(format!("{id}.json")),
        id.to_owned(),
    ))
}

pub fn read(path: &Path) -> Result<Value> {
    let text = fs::read_to_string(path).context("this run has no record")?;
    Ok(serde_json::from_str(&text)?)
}

pub fn save(path: &Path, record: &Value) -> Result<()> {
    write(path, &serde_json::to_string_pretty(record)?)
}

/// Replaces a file in one step, so a crash or a full disk leaves the old one, never half
/// of the new one.
pub fn write(path: &Path, text: &str) -> Result<()> {
    let mut name = path
        .file_name()
        .context("a file without a name")?
        .to_owned();
    // Two writers at once must not share one.
    name.push(format!(".{:?}.tmp", std::thread::current().id()).replace(['(', ')'], ""));
    let new = path.with_file_name(name);
    fs::write(&new, text)
        .and_then(|()| fs::rename(&new, path))
        .inspect_err(|_| drop(fs::remove_file(&new)))
        .with_context(|| format!("could not save {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_a_file_and_leaves_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.json");
        write(&path, "one").unwrap();
        write(&path, "two").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(file(dir.path(), "planforge/../x").is_err());
    }
}

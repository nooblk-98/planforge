//! Skills the user installed for one stage. A skill is a folder with a `SKILL.md`.
//!
//! Each stage keeps its own folder, laid out as a Claude Code plugin so Claude can load it
//! with `--plugin-dir`. OpenCode reads the same `skills` folder through `skills.paths`.
use crate::{process, stage::Stage};
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PLUGIN: &str = r#"{"name":"planforge","version":"1.0.0"}"#;
/// How far below the source folder a `SKILL.md` is looked for.
const MAX_DEPTH: u32 = 4;

/// The skills installed for one stage.
#[derive(Debug, Clone)]
pub struct SkillSet {
    pub plugin_dir: PathBuf,
    pub names: Vec<String>,
}

impl SkillSet {
    pub fn skills_dir(&self) -> PathBuf {
        self.plugin_dir.join("skills")
    }
}

fn plugin_dir(data: &Path, stage: Stage) -> PathBuf {
    data.join("skills").join(stage.name())
}

/// Every skill installed for `stage`, or `None`. All of them are used.
pub fn installed(data: &Path, stage: Stage) -> Result<Option<SkillSet>> {
    let plugin_dir = plugin_dir(data, stage);
    let skills = plugin_dir.join("skills");
    if !skills.is_dir() {
        return Ok(None);
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(skills)? {
        let entry = entry?;
        if entry.path().join("SKILL.md").is_file() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok((!names.is_empty()).then_some(SkillSet { plugin_dir, names }))
}

/// Installs every skill in `source`, a local folder or a git URL, for each of `stages`.
/// Returns their names. Nothing is installed if one of them is refused.
pub fn add(data: &Path, stages: &[Stage], source: &str) -> Result<Vec<String>> {
    let is_url = source.contains("://") || source.starts_with("git@");
    if !is_url {
        return install(data, stages, Path::new(source));
    }
    let id = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let clone = data.join("tmp").join(id.to_string());
    fs::create_dir_all(data.join("tmp"))?;
    let mut cmd = Command::new("git");
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .args(["clone", "--depth", "1", "--quiet", "--", source])
        .arg(&clone);
    let result = process::run(cmd, "", Duration::from_secs(300)).and_then(|out| {
        if !out.success {
            bail!("git clone failed: {}", out.stderr.trim());
        }
        install(data, stages, &clone)
    });
    // Git marks its files read-only, so this can fail on Windows. Leftovers are harmless.
    let _ = fs::remove_dir_all(&clone);
    result
}

fn install(data: &Path, stages: &[Stage], source: &Path) -> Result<Vec<String>> {
    if !source.is_dir() {
        bail!("{} is not a folder or a git URL", source.display());
    }
    let mut found = Vec::new();
    find(source, 0, &mut found)?;
    if found.is_empty() {
        bail!("no SKILL.md found in {}", source.display());
    }
    let skills = found
        .iter()
        .map(|dir| Ok((check(dir)?, dir)))
        .collect::<Result<Vec<_>>>()?;
    let mut names = Vec::new();
    for (name, dir) in &skills {
        if names.contains(name) {
            bail!("two skills are both named {name}");
        }
        names.push(name.clone());
        for &stage in stages {
            let plugin = plugin_dir(data, stage);
            fs::create_dir_all(plugin.join(".claude-plugin"))?;
            fs::write(plugin.join(".claude-plugin/plugin.json"), PLUGIN)?;
            let target = plugin.join("skills").join(name);
            if target.exists() {
                fs::remove_dir_all(&target)?;
            }
            copy(dir, &target)?;
        }
    }
    names.sort();
    Ok(names)
}

pub fn remove(data: &Path, stages: &[Stage], name: &str) -> Result<()> {
    if !valid_name(name) {
        bail!("{name} is not a skill name");
    }
    let mut removed = false;
    for &stage in stages {
        let dir = plugin_dir(data, stage).join("skills").join(name);
        if dir.is_dir() {
            fs::remove_dir_all(dir)?;
            removed = true;
        }
    }
    if !removed {
        bail!("{name} is not installed there");
    }
    Ok(())
}

fn find(dir: &Path, depth: u32, found: &mut Vec<PathBuf>) -> Result<()> {
    if dir.join("SKILL.md").is_file() {
        found.push(dir.to_path_buf());
        return Ok(());
    }
    if depth == MAX_DEPTH {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        // `file_type` does not follow links, so a link cannot lead the search outside.
        if entry.file_type()?.is_dir() && entry.file_name() != ".git" {
            find(&entry.path(), depth + 1, found)?;
        }
    }
    Ok(())
}

/// Returns the skill's name, or why it cannot be installed.
fn check(dir: &Path) -> Result<String> {
    let path = dir.join("SKILL.md");
    let text =
        fs::read_to_string(&path).with_context(|| format!("could not read {}", path.display()))?;
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let header: Vec<&str> = if lines.next().map(str::trim_end) == Some("---") {
        lines.take_while(|line| line.trim_end() != "---").collect()
    } else {
        Vec::new()
    };
    let value = |key: &str| {
        header
            .iter()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
            .map(|v| v.trim().trim_matches(['"', '\'']).to_owned())
    };
    // Hooks are commands that would run outside the read-only tools.
    if header
        .iter()
        .any(|line| line.trim_start().starts_with("hooks:"))
    {
        bail!("{} declares hooks, which run commands", path.display());
    }
    // OpenCode ignores a skill that has no description.
    if value("description").is_none() {
        bail!("{} needs a `description` at the top", path.display());
    }
    let name = value("name").unwrap_or_default();
    if !valid_name(&name) {
        bail!(
            "{} needs a `name` of lowercase letters, digits and hyphens",
            path.display()
        );
    }
    Ok(name)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Copies files and folders. Links are left out, as they can point anywhere.
fn copy(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() && entry.file_name() != ".git" {
            copy(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(dir: &Path, header: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("SKILL.md"), format!("---\n{header}\n---\nBody\n")).unwrap();
    }

    #[test]
    fn each_stage_keeps_its_own_skills() {
        let temp = tempfile::tempdir().unwrap();
        let (data, source) = (temp.path().join("data"), temp.path().join("source"));
        skill(&source.join("a"), "name: tdd\ndescription: Test first");
        skill(
            &source.join("b/c"),
            "name: \"style\"\ndescription: House style",
        );

        let names = add(&data, &[Stage::Work], source.to_str().unwrap()).unwrap();
        assert_eq!(names, ["style", "tdd"]);
        let set = installed(&data, Stage::Work).unwrap().unwrap();
        assert_eq!(set.names, ["style", "tdd"]);
        assert!(set.plugin_dir.join(".claude-plugin/plugin.json").is_file());
        assert!(installed(&data, Stage::Plan).unwrap().is_none());

        remove(&data, &[Stage::Work], "tdd").unwrap();
        assert_eq!(
            installed(&data, Stage::Work).unwrap().unwrap().names,
            ["style"]
        );
    }

    #[test]
    fn unsafe_or_incomplete_skills_are_refused() {
        let temp = tempfile::tempdir().unwrap();
        for header in [
            "name: x\ndescription: d\nhooks:\n  Stop: []",
            "name: ../x\ndescription: d",
            "name: x",
        ] {
            let source = temp.path().join("source");
            skill(&source, header);
            assert!(add(temp.path(), &Stage::ALL, source.to_str().unwrap()).is_err());
        }
        assert!(installed(temp.path(), Stage::Plan).unwrap().is_none());
    }
}

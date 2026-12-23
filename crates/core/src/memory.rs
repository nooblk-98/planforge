//! What XForge knows about one project, as plain Markdown the user can edit.
use crate::process;
use anyhow::{bail, Result};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

const REQUIREMENTS: &str = "requirements.md";
const FILES: &[&str] = &[
    REQUIREMENTS,
    "architecture.md",
    "decisions.md",
    "lessons.md",
];
/// Enough for a lasting rule; anything longer is a task, not a requirement.
const MAX_REQUIREMENT: usize = 300;

pub struct Memory {
    pub dir: PathBuf,
}

/// The projects someone has a turn in, by memory folder.
static TAKEN: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static FREED: Condvar = Condvar::new();

/// See `Memory::turn`.
pub struct Turn(PathBuf);

impl Drop for Turn {
    fn drop(&mut self) {
        let mut taken = TAKEN.lock().unwrap_or_else(PoisonError::into_inner);
        taken.remove(&self.0);
        FREED.notify_all();
    }
}

/// `%APPDATA%\PlanForge` on Windows; override with PLANFORGE_HOME. The folder keeps the
/// app's first name, so nobody's chats and settings are left behind.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = env::var_os("PLANFORGE_HOME") {
        return PathBuf::from(dir);
    }
    if cfg!(windows) {
        if let Some(dir) = env::var_os("APPDATA") {
            return Path::new(&dir).join("PlanForge");
        }
    }
    Path::new(&env::var_os("HOME").unwrap_or_default()).join(".local/share/planforge")
}

impl Memory {
    pub fn open(data: &Path, repo: &Path) -> Result<Self> {
        let dir = data.join("projects").join(project_key(repo));
        fs::create_dir_all(&dir)?;
        for name in FILES {
            let path = dir.join(name);
            if !path.exists() {
                fs::write(path, "")?;
            }
        }
        Ok(Self { dir })
    }

    /// Waits until no other run changes this project's folder, branches or memory. Runs work
    /// side by side in their own copies, but these are shared. Keep it short, and never take
    /// a second turn while holding one.
    pub fn turn(&self) -> Result<Turn> {
        let mut taken = TAKEN.lock().unwrap_or_else(PoisonError::into_inner);
        while !taken.insert(self.dir.clone()) {
            if process::stopped() {
                bail!("Stopped by you");
            }
            taken = FREED
                .wait_timeout(taken, Duration::from_millis(200))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        Ok(Turn(self.dir.clone()))
    }

    /// The memory as prompt text, or an empty string for a new project.
    pub fn as_prompt(&self) -> Result<String> {
        let mut text = String::new();
        for name in FILES {
            let body = fs::read_to_string(self.dir.join(name))?;
            if !body.trim().is_empty() {
                text += &format!("## {name}\n{}\n\n", body.trim());
            }
        }
        Ok(text)
    }

    /// Keeps what the user asks of this project from now on, and returns what was new.
    pub fn add_requirements(&self, asked: &[String]) -> Result<Vec<String>> {
        let _turn = self.turn()?;
        let path = self.dir.join(REQUIREMENTS);
        let mut text = fs::read_to_string(&path)?;
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        let mut added = Vec::new();
        for requirement in asked {
            let requirement: String = one_line(requirement)
                .chars()
                .take(MAX_REQUIREMENT)
                .collect();
            let line = format!("- {requirement}");
            if requirement.is_empty() || text.lines().any(|l| l.eq_ignore_ascii_case(&line)) {
                continue;
            }
            text += &line;
            text.push('\n');
            added.push(requirement);
        }
        if !added.is_empty() {
            crate::records::write(&path, &text)?;
        }
        Ok(added)
    }

    pub fn forget_requirement(&self, requirement: &str) -> Result<()> {
        let _turn = self.turn()?;
        let path = self.dir.join(REQUIREMENTS);
        let line = format!("- {requirement}");
        let kept: String = fs::read_to_string(&path)?
            .lines()
            .filter(|l| *l != line)
            .map(|l| format!("{l}\n"))
            .collect();
        crate::records::write(&path, &kept)
    }

    /// Call only with lessons the user approved. Bad memory repeats a mistake forever.
    pub fn add_lesson(&self, lesson: &str) -> Result<()> {
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(self.dir.join("lessons.md"))?;
        writeln!(file, "- {}", one_line(lesson))?;
        Ok(())
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Folder name plus a stable hash of the path, so two repos named `api` stay separate.
pub(crate) fn project_key(repo: &Path) -> String {
    let full = repo.to_string_lossy().replace('\\', "/");
    let full = if cfg!(windows) {
        full.to_lowercase()
    } else {
        full
    };
    // FNV-1a: the standard library's hasher may change between Rust versions.
    let hash = full.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    let name: String = full
        .rsplit('/')
        .next()
        .unwrap_or("project")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!("{name}-{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_with_the_same_name_keep_separate_memory() {
        let data = tempfile::tempdir().unwrap();
        let a = Memory::open(data.path(), Path::new("/work/one/api")).unwrap();
        let b = Memory::open(data.path(), Path::new("/work/two/api")).unwrap();
        a.add_lesson("use tabs").unwrap();
        assert!(a.as_prompt().unwrap().contains("use tabs"));
        assert_eq!(b.as_prompt().unwrap(), "");
    }

    #[test]
    fn a_requirement_is_kept_once_until_forgotten() {
        let data = tempfile::tempdir().unwrap();
        let memory = Memory::open(data.path(), Path::new("/work/app")).unwrap();
        let asked = [
            "Use  tabs".to_owned(),
            "use tabs".to_owned(),
            " ".to_owned(),
        ];
        assert_eq!(memory.add_requirements(&asked).unwrap(), ["Use tabs"]);
        assert!(memory.add_requirements(&asked).unwrap().is_empty());
        assert!(memory.as_prompt().unwrap().contains("- Use tabs"));
        memory.forget_requirement("Use tabs").unwrap();
        assert_eq!(memory.as_prompt().unwrap(), "");
    }
}

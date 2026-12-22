//! What PlanForge knows about one project, as plain Markdown the user can edit.
use anyhow::Result;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const FILES: &[&str] = &["architecture.md", "decisions.md", "lessons.md"];

pub struct Memory {
    pub dir: PathBuf,
}

/// `%APPDATA%\PlanForge` on Windows; override with PLANFORGE_HOME.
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

    /// Call only with lessons the user approved. Bad memory repeats a mistake forever.
    pub fn add_lesson(&self, lesson: &str) -> Result<()> {
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(self.dir.join("lessons.md"))?;
        writeln!(
            file,
            "- {}",
            lesson.split_whitespace().collect::<Vec<_>>().join(" ")
        )?;
        Ok(())
    }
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
}

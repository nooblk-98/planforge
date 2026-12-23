//! Conversations, kept per project so a later message carries one on.
use anyhow::{Context, Result};
use planforge_core::{git, memory, records};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Serialize, Deserialize)]
pub struct Chat {
    /// When it began, in milliseconds.
    pub id: String,
    /// Set when the user renames it.
    #[serde(default)]
    pub title: Option<String>,
    pub turns: Vec<planforge_core::context::Turn>,
    /// The runs that belong to it.
    #[serde(default)]
    pub branches: Vec<String>,
}

fn folder(path: &Path) -> Result<PathBuf> {
    let memory = memory::Memory::open(&memory::data_dir(), &git::root(path)?)?;
    Ok(memory.dir.join("chats"))
}

fn file(path: &Path, id: &str) -> Result<PathBuf> {
    let id = Some(id)
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
        .context("That is not a chat.")?;
    Ok(folder(path)?.join(format!("{id}.json")))
}

fn read(file: &Path) -> Result<Chat> {
    Ok(serde_json::from_str(&fs::read_to_string(file)?)?)
}

fn write(file: &Path, chat: &Chat) -> Result<()> {
    fs::create_dir_all(file.parent().context("a file without a folder")?)?;
    let text = serde_json::to_string_pretty(chat)?;
    // Opening a chat saves it as it was, which must not make it the newest.
    if fs::read_to_string(file).is_ok_and(|old| old == text) {
        return Ok(());
    }
    records::write(file, &text)
}

/// The newest first, by when each was last used.
pub fn list(path: &Path) -> Result<Vec<Chat>> {
    let folder = folder(path)?;
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut files: Vec<_> = fs::read_dir(folder)?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let used = entry.metadata().ok()?.modified().ok()?;
            Some((used.duration_since(UNIX_EPOCH).ok()?, entry.path()))
        })
        .collect();
    files.sort_by(|a, b| b.cmp(a));
    Ok(files
        .iter()
        .take(30)
        .filter_map(|(_, file)| read(file).ok())
        .collect())
}

pub fn save(path: &Path, mut chat: Chat) -> Result<()> {
    let file = file(path, &chat.id)?;
    chat.title = read(&file).ok().and_then(|old| old.title);
    write(&file, &chat)
}

pub fn rename(path: &Path, id: &str, title: &str) -> Result<()> {
    let file = file(path, id)?;
    let mut chat = read(&file)?;
    chat.title = (!title.is_empty()).then(|| title.to_owned());
    write(&file, &chat)
}

/// Returns the runs it had, for their copies to be removed too.
pub fn delete(path: &Path, id: &str) -> Result<Vec<String>> {
    let file = file(path, id)?;
    let branches = read(&file)?.branches;
    fs::remove_file(file)?;
    Ok(branches)
}

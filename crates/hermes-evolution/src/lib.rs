//! Hermes self-evolution core, a functional port of the Hermes agent's memory
//! and skill systems: character-budgeted memory files, a category-sorted skill
//! store with SHA-256 version tracking and a security guard, per-skill usage
//! telemetry, session observation parsing, and the distillation step that turns
//! session material into memory notes and skills. Nothing here touches the
//! network or starts processes.

pub mod distill;
pub mod guard;
pub mod inject;
pub mod memory;
pub mod observe;
pub mod redact;
pub mod select;
pub mod skill;
pub mod usage;

use std::path::{Path, PathBuf};

/// One directory tree holding all evolution state of an installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvolutionStore {
    root: PathBuf,
}

impl EvolutionStore {
    /// Open the store rooted at `root`. Directories are created on first write.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `memory/`, which holds `MEMORY.md` and `USER.md`.
    #[must_use]
    pub fn memory_dir(&self) -> PathBuf {
        self.root.join("memory")
    }

    /// `skills/<category>/<name>/SKILL.md`.
    #[must_use]
    pub fn skills_dir(&self) -> PathBuf {
        self.root.join("skills")
    }

    /// `observations/`, one JSON line file and one conversation snapshot per session.
    #[must_use]
    pub fn observations_dir(&self) -> PathBuf {
        self.root.join("observations")
    }

    /// `state/`, which holds the usage ledger and the distillation bookkeeping.
    #[must_use]
    pub fn state_dir(&self) -> PathBuf {
        self.root.join("state")
    }
}

/// Replace `path` with `contents` through a sibling temporary file so a reader
/// never observes a half-written file.
pub fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut staging = path.as_os_str().to_os_string();
    staging.push(".tmp-");
    staging.push(std::process::id().to_string());
    let staging = PathBuf::from(staging);
    std::fs::write(&staging, contents)?;
    match std::fs::rename(&staging, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&staging);
            Err(error)
        }
    }
}

/// The UTC time as an RFC 3339 string with second precision.
#[must_use]
pub fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

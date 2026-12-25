use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::skill::skill_key;

/// The ledger file, written beside the skills directory.
pub const USAGE_FILE: &str = ".usage.json";
/// Days an agent-created skill goes unused before it counts as stale.
pub const STALE_AFTER_DAYS: i64 = 30;

/// Where a skill is in its life cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SkillState {
    /// Listed and injected.
    #[default]
    Active,
    /// Unused for a long time; still listed, with a warning.
    Stale,
    /// Kept on disk but never injected.
    Archived,
}

/// What the assistant has done with one skill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillUsage {
    /// Times the skill was injected into a session.
    pub use_count: u64,
    /// Times a person looked at the skill.
    pub view_count: u64,
    /// Times the skill's content was changed.
    pub patch_count: u64,
    /// Life-cycle state.
    pub state: SkillState,
    /// A pinned skill is never archived or pruned.
    pub pinned: bool,
    /// The distiller created it, as opposed to a person.
    pub agent_created: bool,
    /// RFC 3339 time of the last injection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<String>,
    /// RFC 3339 time of the last content change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_patched_at: Option<String>,
}

impl Default for SkillUsage {
    fn default() -> Self {
        Self {
            use_count: 0,
            view_count: 0,
            patch_count: 0,
            state: SkillState::Active,
            pinned: false,
            agent_created: false,
            last_used_at: None,
            last_patched_at: None,
        }
    }
}

/// Usage by `category/name` key, in sorted order.
pub type UsageLedger = BTreeMap<String, SkillUsage>;

/// Why the ledger could not be read or written.
#[derive(Debug, thiserror::Error)]
#[error("could not {action} usage ledger {path}: {source}")]
pub struct UsageError {
    /// `read`, `write` or `parse`.
    pub action: &'static str,
    /// The ledger file.
    pub path: PathBuf,
    /// The underlying error.
    #[source]
    pub source: Box<dyn std::error::Error + Send + Sync>,
}

fn ledger_path(dir: &Path) -> PathBuf {
    dir.join(USAGE_FILE)
}

/// Read the ledger. A missing or empty file is an empty ledger.
pub fn load(dir: &Path) -> Result<UsageLedger, UsageError> {
    let path = ledger_path(dir);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(UsageLedger::new()),
        Err(source) => {
            return Err(UsageError {
                action: "read",
                path,
                source: Box::new(source),
            });
        }
    };
    if text.trim().is_empty() {
        return Ok(UsageLedger::new());
    }
    serde_json::from_str(&text).map_err(|source| UsageError {
        action: "parse",
        path,
        source: Box::new(source),
    })
}

/// Write the ledger through a sibling temporary file.
pub fn save(dir: &Path, ledger: &UsageLedger) -> Result<(), UsageError> {
    std::fs::create_dir_all(dir).map_err(|source| UsageError {
        action: "write",
        path: dir.to_path_buf(),
        source: Box::new(source),
    })?;
    let path = ledger_path(dir);
    let text = serde_json::to_string_pretty(ledger).map_err(|source| UsageError {
        action: "parse",
        path: path.clone(),
        source: Box::new(source),
    })?;
    crate::write_atomic(&path, &text).map_err(|source| UsageError {
        action: "write",
        path,
        source: Box::new(source),
    })
}

/// Record one injection of a skill, creating its row on first use.
pub fn bump_use<'a>(
    ledger: &'a mut UsageLedger,
    category: &str,
    name: &str,
    now: &str,
) -> &'a mut SkillUsage {
    let usage = ledger.entry(skill_key(category, name)).or_default();
    usage.use_count += 1;
    usage.last_used_at = Some(now.to_string());
    usage
}

/// Record one content change, creating the row on first change.
pub fn bump_patch<'a>(
    ledger: &'a mut UsageLedger,
    category: &str,
    name: &str,
    now: &str,
) -> &'a mut SkillUsage {
    let usage = ledger.entry(skill_key(category, name)).or_default();
    usage.patch_count += 1;
    usage.last_patched_at = Some(now.to_string());
    usage
}

/// Forget a deleted skill.
pub fn forget(ledger: &mut UsageLedger, category: &str, name: &str) {
    ledger.remove(&skill_key(category, name));
}

/// An agent-created skill nobody has used for a while.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleSkill {
    /// `category/name`.
    pub key: String,
    /// Days since the last change, or since creation.
    pub idle_days: i64,
}

/// The agent-created skills that have gone unused for `stale_after_days`.
pub fn stale_report(
    ledger: &UsageLedger,
    stale_after_days: i64,
    now: &chrono::DateTime<chrono::Utc>,
) -> Vec<StaleSkill> {
    let mut stale = Vec::new();
    for (key, usage) in ledger {
        if !usage.agent_created || usage.pinned || usage.state == SkillState::Archived {
            continue;
        }
        let Some(last) = usage
            .last_used_at
            .as_deref()
            .or(usage.last_patched_at.as_deref())
        else {
            continue;
        };
        let Ok(last) = chrono::DateTime::parse_from_rfc3339(last) else {
            continue;
        };
        let idle_days = (now.signed_duration_since(last).num_days()).max(0);
        if idle_days >= stale_after_days {
            stale.push(StaleSkill {
                key: key.clone(),
                idle_days,
            });
        }
    }
    stale
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    #[test]
    fn the_ledger_round_trips_and_counts_per_skill() {
        let dir = dir();
        let mut ledger = load(dir.path()).expect("empty ledger");
        bump_use(
            &mut ledger,
            "auto-generated",
            "verify",
            "2026-12-25T00:00:00Z",
        )
        .agent_created = true;
        bump_use(
            &mut ledger,
            "auto-generated",
            "verify",
            "2026-12-25T01:00:00Z",
        );
        bump_patch(
            &mut ledger,
            "auto-generated",
            "verify",
            "2026-12-25T01:00:00Z",
        );
        bump_use(
            &mut ledger,
            "testing",
            "run-flaky-twice",
            "2026-12-25T01:00:00Z",
        );
        save(dir.path(), &ledger).expect("save");

        let mut ledger = load(dir.path()).expect("ledger");
        let usage = &ledger["auto-generated/verify"];
        assert_eq!((usage.use_count, usage.patch_count), (2, 1));
        assert_eq!(usage.last_used_at.as_deref(), Some("2026-12-25T01:00:00Z"));
        assert!(usage.agent_created);

        let now = chrono::DateTime::parse_from_rfc3339("2027-02-01T00:00:00Z")
            .expect("date")
            .with_timezone(&chrono::Utc);
        let stale = stale_report(&ledger, STALE_AFTER_DAYS, &now);
        assert_eq!(stale.len(), 1);
        assert_eq!(stale[0].key, "auto-generated/verify");
        assert!(stale[0].idle_days >= 30);
        forget(&mut ledger, "auto-generated", "verify");
        assert_eq!(ledger.len(), 1);
    }
}

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use clap::Subcommand;
use coding_assistant_hermes_evolution as evolution;
use evolution::memory::MemoryTarget;
use evolution::skill::skill_key;
use serde_json::Value;

/// The store the command-line tools work on.
#[must_use]
pub fn data_dir_or_default(data_dir: Option<PathBuf>) -> PathBuf {
    data_dir.unwrap_or_else(crate::serve::default_data_dir)
}

/// What to do with the learned skills.
#[derive(Debug, Subcommand)]
pub enum SkillsCommand {
    /// List every learned skill.
    List,
    /// Print one skill, named `category/name` or by its name alone.
    Show {
        /// The skill to print.
        skill: String,
    },
    /// Delete one skill, named `category/name` or by its name alone.
    Delete {
        /// The skill to delete.
        skill: String,
    },
}

/// What to do with the memory notes.
#[derive(Debug, Subcommand)]
pub enum MemoryCommand {
    /// Print the memory notes and the user profile.
    Show,
    /// Add a note.
    Add {
        /// `memory` for what was learned about projects, `user` for who the user is.
        #[arg(value_parser = memory_target)]
        target: MemoryTarget,
        /// The note.
        text: String,
    },
    /// Remove the note that matches the text exactly.
    Remove {
        /// `memory` or `user`.
        #[arg(value_parser = memory_target)]
        target: MemoryTarget,
        /// The note to remove.
        text: String,
    },
    /// Empty one of the two files.
    Clear {
        /// `memory` or `user`.
        #[arg(value_parser = memory_target)]
        target: MemoryTarget,
    },
}

/// Summarise what the store holds.
pub fn status(data_dir: &Path) -> Result<(), String> {
    let store = evolution::EvolutionStore::new(data_dir);
    let settings = crate::settings::Settings::load(&store)?;
    println!("Hermes store: {}", data_dir.display());
    println!(
        "Memory injection {}, skill injection {}, distillation {} every {} s",
        on_off(settings.memory_inject),
        on_off(settings.skills_inject),
        if settings.evolve_enabled { "on" } else { "off" },
        settings.evolve_interval_s
    );
    for target in [MemoryTarget::Memory, MemoryTarget::User] {
        let file = evolution::memory::load(&store.memory_dir(), target)
            .map_err(|error| error.to_string())?;
        println!(
            "{}: {} note(s), {}/{} characters",
            target.title(),
            file.entries.len(),
            file.chars_in_use(),
            target.char_limit()
        );
    }
    let skills_dir = store.skills_dir();
    let skills = evolution::skill::list_skills(&skills_dir).map_err(|error| error.to_string())?;
    let ledger = evolution::usage::load(&skills_dir).map_err(|error| error.to_string())?;
    let active = skills
        .iter()
        .filter(|skill| {
            ledger
                .get(&skill_key(&skill.meta.category, &skill.meta.name))
                .is_none_or(|usage| usage.state != evolution::usage::SkillState::Archived)
        })
        .count();
    println!("Skills: {} ({} active)", skills.len(), active);
    let mut newest = None;
    let mut sessions = 0;
    for entry in std::fs::read_dir(store.observations_dir())
        .into_iter()
        .flatten()
        .flatten()
    {
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.ends_with(".conversation.txt"))
        {
            sessions += 1;
            if let Ok(modified) = entry.metadata().and_then(|meta| meta.modified())
                && newest.is_none_or(|before: DateTime<Utc>| modified > before.into())
            {
                newest = Some(DateTime::<Utc>::from(modified));
            }
        }
    }
    match newest {
        Some(newest) => println!(
            "Sessions observed: {sessions}, the last one at {}",
            newest.to_rfc3339()
        ),
        None => println!("Sessions observed: {sessions}"),
    }
    match crate::evolve::last_record(&store) {
        None => println!("Distillation: never run"),
        Some(record) if !record.ok => println!(
            "Distillation: {} failed: {}",
            record.at,
            record.error.as_deref().unwrap_or("without a reason")
        ),
        Some(record) => match record.report {
            Some(report) => println!(
                "Distillation: {} added {} memory note(s), {} profile note(s) and {} skill(s), improved {}, refused {}",
                record.at,
                report.memory_added.len(),
                report.user_added.len(),
                report.skills_created.len(),
                report.skills_improved.len(),
                report.rejected.len()
            ),
            None => println!(
                "Distillation: {} ({})",
                record.at,
                record.skipped.as_deref().unwrap_or("nothing changed")
            ),
        },
    }
    Ok(())
}

/// `category/name`, or the one skill with that name.
fn locate(skills_dir: &Path, reference: &str) -> Result<(String, String), String> {
    let reference = reference.trim().trim_matches('/');
    if let Some((category, name)) = reference.split_once('/') {
        return Ok((category.to_string(), name.to_string()));
    }
    let matches = evolution::skill::list_skills(skills_dir)
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter(|skill| skill.meta.name == reference)
        .collect::<Vec<_>>();
    match matches.as_slice() {
        [] => Err(format!("there is no skill named {reference:?}")),
        [only] => Ok((only.meta.category.clone(), only.meta.name.clone())),
        many => {
            let names = many
                .iter()
                .map(|skill| format!("{}/{}", skill.meta.category, skill.meta.name))
                .collect::<Vec<_>>()
                .join(", ");
            Err(format!(
                "{reference:?} matches several skills; name it as category/name: {names}"
            ))
        }
    }
}

/// List, print or delete skills.
pub fn skills(command: &SkillsCommand, data_dir: &Path) -> Result<(), String> {
    let store = evolution::EvolutionStore::new(data_dir);
    let skills_dir = store.skills_dir();
    match command {
        SkillsCommand::List => {
            let skills =
                evolution::skill::list_skills(&skills_dir).map_err(|error| error.to_string())?;
            let ledger = evolution::usage::load(&skills_dir).map_err(|error| error.to_string())?;
            if skills.is_empty() {
                println!("No skills learned yet.");
            }
            for skill in &skills {
                let usage = ledger.get(&skill_key(&skill.meta.category, &skill.meta.name));
                let state = usage.map_or("active", |usage| match usage.state {
                    evolution::usage::SkillState::Active => "active",
                    evolution::usage::SkillState::Stale => "stale",
                    evolution::usage::SkillState::Archived => "archived",
                });
                println!(
                    "{}/{}  uses={}  {state}  {}",
                    skill.meta.category,
                    skill.meta.name,
                    usage.map_or(0, |usage| usage.use_count),
                    skill.meta.description
                );
            }
        }
        SkillsCommand::Show { skill } => {
            let (category, name) = locate(&skills_dir, skill)?;
            let loaded = evolution::skill::load_skill(&skills_dir, &category, &name)
                .map_err(|error| error.to_string())?;
            print!("{}", evolution::skill::render_skill(&loaded));
        }
        SkillsCommand::Delete { skill } => {
            let (category, name) = locate(&skills_dir, skill)?;
            let deleted = evolution::skill::delete_skill(&skills_dir, &category, &name)
                .map_err(|error| error.to_string())?;
            if deleted {
                let mut ledger =
                    evolution::usage::load(&skills_dir).map_err(|error| error.to_string())?;
                evolution::usage::forget(&mut ledger, &category, &name);
                evolution::usage::save(&skills_dir, &ledger).map_err(|error| error.to_string())?;
                println!("Deleted {category}/{name}.");
            } else {
                println!("There is no skill {category}/{name}.");
            }
        }
    }
    Ok(())
}

/// Show or edit the memory notes.
pub fn memory(command: &MemoryCommand, data_dir: &Path) -> Result<(), String> {
    let store = evolution::EvolutionStore::new(data_dir);
    let memory_dir = store.memory_dir();
    let show = |target: MemoryTarget| -> Result<(), String> {
        let file =
            evolution::memory::load(&memory_dir, target).map_err(|error| error.to_string())?;
        println!(
            "{} ({}: {}/{} characters)",
            target.title(),
            target.file_name(),
            file.chars_in_use(),
            target.char_limit()
        );
        for entry in &file.entries {
            println!("- {entry}");
        }
        println!();
        Ok(())
    };
    match command {
        MemoryCommand::Show => {
            for target in [MemoryTarget::Memory, MemoryTarget::User] {
                show(target)?;
            }
        }
        MemoryCommand::Add { target, text } => {
            let added = evolution::memory::add(&memory_dir, *target, text)
                .map_err(|error| error.to_string())?;
            let label = target.label();
            if added {
                println!("Added the note to {label}.");
            } else {
                println!("That note is already in {label}.");
            }
        }
        MemoryCommand::Remove { target, text } => {
            let removed = evolution::memory::remove(&memory_dir, *target, text)
                .map_err(|error| error.to_string())?;
            println!("Removed {removed} note(s) from {}.", target.label());
        }
        MemoryCommand::Clear { target } => {
            evolution::memory::clear(&memory_dir, *target).map_err(|error| error.to_string())?;
            println!("Emptied {}.", target.file_name());
        }
    }
    Ok(())
}

/// Ask a running server to distil now, and wait for the result.
pub async fn evolve(url: &str) -> Result<(), String> {
    let url = format!("{}/hermes/evolve?wait=true", url.trim_end_matches('/'));
    let response = crate::serve::http_client()?
        .post(&url)
        .timeout(Duration::from_secs(300))
        .send()
        .await
        .map_err(|error| format!("no Hermes agent server answered at {url}: {error}"))?;
    let record: Value = response
        .json()
        .await
        .map_err(|error| format!("the answer of {url} is not a distillation record: {error}"))?;
    if record["ok"] != Value::Bool(true) {
        return Err(format!(
            "the distillation failed: {}",
            record["error"].as_str().unwrap_or("without a reason")
        ));
    }
    let report = &record["report"];
    match report.as_object() {
        None => println!(
            "Distillation at {}: {}",
            record["at"].as_str().unwrap_or("?"),
            record["skipped"].as_str().unwrap_or("nothing changed")
        ),
        Some(_) => println!(
            "Distillation at {} from {} session(s): {} memory note(s), {} profile note(s), {} new skill(s), {} improved, {} refused",
            record["at"].as_str().unwrap_or("?"),
            record["sessions"].as_array().map(Vec::len).unwrap_or(0),
            report["memory_added"].as_array().map(Vec::len).unwrap_or(0),
            report["user_added"].as_array().map(Vec::len).unwrap_or(0),
            report["skills_created"]
                .as_array()
                .map(Vec::len)
                .unwrap_or(0),
            report["skills_improved"]
                .as_array()
                .map(Vec::len)
                .unwrap_or(0),
            report["rejected"].as_array().map(Vec::len).unwrap_or(0)
        ),
    }
    Ok(())
}

fn on_off(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

fn memory_target(value: &str) -> Result<MemoryTarget, String> {
    match value.trim() {
        "memory" => Ok(MemoryTarget::Memory),
        "user" => Ok(MemoryTarget::User),
        other => Err(format!("{other:?} is not memory or user")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skills_are_found_by_name_when_it_is_unique() {
        let dir = tempfile::tempdir().expect("tempdir");
        let skills_dir = dir.path().join("skills");
        evolution::skill::create_skill(
            &skills_dir,
            "testing",
            "fix-flaky-test",
            "d",
            "1. Run it twice.",
        )
        .expect("skill");
        evolution::skill::create_skill(&skills_dir, "docs", "release-notes", "d", "1. Write them.")
            .expect("skill");
        evolution::skill::create_skill(
            &skills_dir,
            "auto-generated",
            "release-notes",
            "d",
            "1. Write them.",
        )
        .expect("skill");
        assert_eq!(
            locate(&skills_dir, "fix-flaky-test").expect("located"),
            ("testing".to_string(), "fix-flaky-test".to_string())
        );
        assert_eq!(
            locate(&skills_dir, " docs/release-notes/ ").expect("located"),
            ("docs".to_string(), "release-notes".to_string())
        );
        let ambiguous = locate(&skills_dir, "release-notes").expect_err("ambiguous");
        assert!(
            ambiguous.contains("docs/release-notes")
                && ambiguous.contains("auto-generated/release-notes"),
            "{ambiguous}"
        );
        assert!(
            locate(&skills_dir, "missing")
                .unwrap_err()
                .contains("no skill")
        );
    }
}

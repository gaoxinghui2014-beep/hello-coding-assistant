use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use coding_assistant_hermes_evolution::{EvolutionStore, write_atomic};

/// The file the settings live in, under `state/`.
pub const SETTINGS_FILE: &str = "settings.json";
/// The environment switch that turns memory injection on before a settings
/// file exists.
pub const MEMORY_INJECT_ENV: &str = "CODING_ASSISTANT_HERMES_MEMORY_INJECT";
/// Seconds between two background distillations, unless the settings say otherwise.
pub const DEFAULT_EVOLVE_INTERVAL_S: u64 = 600;
/// The shortest and the longest distillation interval accepted, in seconds.
pub const EVOLVE_INTERVAL_RANGE: (u64, u64) = (30, 86_400);
/// The shortest and the longest observation retention accepted, in days.
pub const RETENTION_RANGE: (u64, u64) = (1, 3_650);

/// What the server does with what it observes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Add the memory notes and the user profile to the system prompt.
    pub memory_inject: bool,
    /// Add the skills that match the first request of a session to the system prompt.
    pub skills_inject: bool,
    /// Distil observed sessions in the background.
    pub evolve_enabled: bool,
    /// Seconds between two background distillations.
    pub evolve_interval_s: u64,
    /// The model the distillation asks, when not the one the session used.
    pub distill_model: Option<String>,
    /// Days a session's observations are kept after its last request.
    pub observation_retention_days: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            memory_inject: false,
            skills_inject: true,
            evolve_enabled: true,
            evolve_interval_s: DEFAULT_EVOLVE_INTERVAL_S,
            distill_model: None,
            observation_retention_days: 14,
        }
    }
}

/// Read `on`, `off`, `true`, `false`, `1`, `0`, `yes` and `no`; an empty value
/// is off.
#[must_use]
pub fn parse_switch(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Some(true),
        "0" | "false" | "off" | "no" | "" => Some(false),
        _ => None,
    }
}

impl Settings {
    /// `state/settings.json`.
    #[must_use]
    pub fn path(store: &EvolutionStore) -> PathBuf {
        store.state_dir().join(SETTINGS_FILE)
    }

    /// The settings before anything was saved: the defaults, with memory
    /// injection taken from the environment.
    #[must_use]
    pub fn from_environment() -> Self {
        let memory_inject = std::env::var(MEMORY_INJECT_ENV)
            .ok()
            .and_then(|value| parse_switch(&value))
            .unwrap_or(false);
        Self {
            memory_inject,
            ..Self::default()
        }
    }

    /// Read the settings. A missing or empty file gives the defaults.
    pub fn load(store: &EvolutionStore) -> Result<Self, String> {
        let path = Self::path(store);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::from_environment());
            }
            Err(error) => return Err(format!("could not read {}: {error}", path.display())),
        };
        if text.trim().is_empty() {
            return Ok(Self::from_environment());
        }
        serde_json::from_str(&text)
            .map_err(|error| format!("{} is not a settings file: {error}", path.display()))
    }

    /// Write the settings through a sibling temporary file.
    pub fn save(&self, store: &EvolutionStore) -> Result<(), String> {
        let path = Self::path(store);
        let text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        write_atomic(&path, &text)
            .map_err(|error| format!("could not write {}: {error}", path.display()))
    }

    /// Keep every value inside the range the server accepts.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        self.evolve_interval_s = self
            .evolve_interval_s
            .clamp(EVOLVE_INTERVAL_RANGE.0, EVOLVE_INTERVAL_RANGE.1);
        self.observation_retention_days = self
            .observation_retention_days
            .clamp(RETENTION_RANGE.0, RETENTION_RANGE.1);
        self.distill_model = self
            .distill_model
            .take()
            .map(|model| model.trim().to_string())
            .filter(|model| !model.is_empty());
        self
    }
}

#[cfg(test)]
mod tests {
    use coding_assistant_hermes_evolution::EvolutionStore;

    use super::*;

    #[test]
    fn switches_read_the_usual_spellings() {
        assert_eq!(parse_switch(" ON "), Some(true));
        assert_eq!(parse_switch("1"), Some(true));
        assert_eq!(parse_switch("True"), Some(true));
        assert_eq!(parse_switch("off"), Some(false));
        assert_eq!(parse_switch(""), Some(false));
        assert_eq!(parse_switch("maybe"), None);
    }

    #[test]
    fn settings_round_trip_and_unknown_fields_are_tolerated() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = EvolutionStore::new(dir.path());
        assert_eq!(
            Settings::load(&store).expect("defaults"),
            Settings::from_environment()
        );
        let path = Settings::path(&store);
        std::fs::create_dir_all(store.state_dir()).expect("state directory");
        std::fs::write(
            &path,
            "{\"memory_inject\": true, \"evolve_interval_s\": 1, \"from_a_newer_version\": 7}",
        )
        .expect("write");
        let loaded = Settings::load(&store).expect("settings");
        assert!(loaded.memory_inject);
        assert_eq!(loaded.evolve_interval_s, 1);
        assert!(loaded.skills_inject);
        let saved = loaded.normalized();
        assert_eq!(saved.evolve_interval_s, EVOLVE_INTERVAL_RANGE.0);
        saved.save(&store).expect("save");
        assert_eq!(Settings::load(&store).expect("reload"), saved);
        std::fs::write(&path, "not json").expect("write");
        assert!(Settings::load(&store).is_err());
    }
}

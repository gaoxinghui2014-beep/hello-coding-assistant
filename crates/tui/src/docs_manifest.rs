use std::collections::HashMap;

use coding_assistant_localization::Locale;
use serde_json::{Value, json};

use crate::tui::shell_key_routing::SHELL_BINDINGS;

#[must_use]
pub fn slash_commands() -> Value {
    let groups = command_groups();
    let mut infos: Vec<_> = crate::commands::command_infos()
        .into_iter()
        .filter(|info| !info.is_unlisted())
        .collect();
    infos.sort_by_key(|info| info.name);
    Value::Array(
        infos
            .into_iter()
            .map(|info| {
                json!({
                    "name": info.name,
                    "aliases": info.aliases,
                    "usage": info.usage,
                    "subcommands": info.subcommands(),
                    "description": info.description_for(Locale::En),
                    "description_key": format!("{:?}", info.description_id),
                    "discovery": format!("{:?}", info.discovery()).to_ascii_lowercase(),
                    "group": groups.get(info.name).copied().unwrap_or(""),
                })
            })
            .collect(),
    )
}

fn command_groups() -> HashMap<&'static str, &'static str> {
    crate::commands::groups::all_command_groups()
        .iter()
        .flat_map(|group| {
            let id = group.id();
            group
                .commands()
                .iter()
                .map(move |command| (command.info().name, id))
        })
        .collect()
}

#[must_use]
pub fn keybindings() -> Value {
    Value::Array(
        SHELL_BINDINGS
            .iter()
            .map(|binding| {
                json!({
                    "id": format!("{:?}", binding.id),
                    "chord": binding.catalog_chord,
                    "focus": format!("{:?}", binding.focus),
                })
            })
            .collect(),
    )
}

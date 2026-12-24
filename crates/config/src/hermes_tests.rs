use anyhow::Result;

use crate::ConfigToml;

#[test]
fn hermes_table_round_trips_through_the_key_value_api() -> Result<()> {
    let mut config = ConfigToml::default();
    assert_eq!(config.get_value("hermes.mode"), None);
    assert_eq!(config.get_value("hermes.url"), None);

    config.set_value("hermes.mode", "hermes")?;
    config.set_value("hermes.url", " http://127.0.0.1:8001 ")?;
    assert_eq!(config.get_value("hermes.mode").as_deref(), Some("hermes"));
    assert_eq!(
        config.get_value("hermes.url").as_deref(),
        Some("http://127.0.0.1:8001")
    );
    assert_eq!(
        config.list_values().get("hermes.mode").map(String::as_str),
        Some("hermes")
    );
    assert_eq!(
        config.list_values().get("hermes.url").map(String::as_str),
        Some("http://127.0.0.1:8001")
    );

    let serialized = toml::to_string_pretty(&config)?;
    assert!(serialized.contains("[hermes]"), "{serialized}");
    let round_tripped: ConfigToml = toml::from_str(&serialized)?;
    assert_eq!(
        round_tripped
            .hermes
            .as_ref()
            .and_then(|hermes| hermes.mode.as_deref()),
        Some("hermes")
    );
    assert_eq!(
        round_tripped.get_value("hermes.url").as_deref(),
        Some("http://127.0.0.1:8001")
    );

    config.unset_value("hermes.mode")?;
    assert_eq!(config.get_value("hermes.mode"), None);
    assert_eq!(
        config.get_value("hermes.url").as_deref(),
        Some("http://127.0.0.1:8001")
    );
    config.unset_value("hermes.url")?;
    assert!(config.hermes.is_none());
    assert!(!toml::to_string_pretty(&config)?.contains("[hermes]"));
    Ok(())
}

#[test]
fn hermes_mode_rejects_unknown_values_without_changing_the_config() {
    let mut config = ConfigToml::default();
    let error = config
        .set_value("hermes.mode", "relay")
        .expect_err("relay is not a mode")
        .to_string();
    assert!(error.contains("expected direct or hermes"), "{error}");
    assert!(config.hermes.is_none());
}

#[test]
fn an_absent_hermes_table_stays_absent() -> Result<()> {
    let config: ConfigToml = toml::from_str("provider = \"deepseek\"\n")?;
    assert!(config.hermes.is_none());
    let serialized = toml::to_string_pretty(&config)?;
    assert!(!serialized.contains("hermes"), "{serialized}");
    Ok(())
}

#[test]
fn hermes_table_survives_unrelated_writes() -> Result<()> {
    let mut config: ConfigToml =
        toml::from_str("[hermes]\nmode = \"hermes\"\nurl = \"https://gateway.example.com\"\n")?;
    config.set_value("verbosity", "concise")?;
    let serialized = toml::to_string_pretty(&config)?;
    let rewritten: ConfigToml = toml::from_str(&serialized)?;
    assert_eq!(
        rewritten.get_value("hermes.mode").as_deref(),
        Some("hermes")
    );
    assert_eq!(
        rewritten.get_value("hermes.url").as_deref(),
        Some("https://gateway.example.com")
    );
    Ok(())
}

#[test]
fn hermes_server_program_round_trips_through_the_key_value_api() -> Result<()> {
    let mut config = ConfigToml::default();
    config.set_value("hermes.bin", " bin/hermes-agent-server.exe ")?;
    assert_eq!(
        config.get_value("hermes.bin").as_deref(),
        Some("bin/hermes-agent-server.exe")
    );
    assert_eq!(
        config.list_values().get("hermes.bin").map(String::as_str),
        Some("bin/hermes-agent-server.exe")
    );
    let rewritten: ConfigToml = toml::from_str(&toml::to_string_pretty(&config)?)?;
    assert_eq!(
        rewritten
            .hermes
            .as_ref()
            .and_then(|hermes| hermes.bin.as_deref()),
        Some(std::path::Path::new("bin/hermes-agent-server.exe"))
    );
    config.unset_value("hermes.bin")?;
    assert!(config.hermes.is_none());
    Ok(())
}

#[test]
fn hermes_server_table_keeps_args_and_environment() -> Result<()> {
    let mut config: ConfigToml = toml::from_str(
        "[hermes]\nmode = \"hermes\"\nbin = \"hermes-agent-server\"\nargs = [\"serve\", \"--port\", \"8001\"]\n\n[hermes.env]\nHERMES_DATA_DIR = \"hermes/data\"\n",
    )?;
    let hermes = config.hermes.as_ref().expect("hermes table");
    assert_eq!(hermes.args, vec!["serve", "--port", "8001"]);
    assert_eq!(
        hermes.env.get("HERMES_DATA_DIR").map(String::as_str),
        Some("hermes/data")
    );
    assert!(
        config
            .get_value("hermes.args")
            .is_some_and(|value| value.contains("serve")),
        "nested keys stay readable"
    );
    config.unset_value("hermes.mode")?;
    assert!(config.hermes.is_some(), "args, env and bin keep the table");
    Ok(())
}

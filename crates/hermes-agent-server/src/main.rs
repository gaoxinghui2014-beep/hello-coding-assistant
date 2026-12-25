use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{ArgAction, Args, Parser, Subcommand};
use coding_assistant_hermes_agent_server as server;
use server::cli::{MemoryCommand, SkillsCommand, data_dir_or_default};
use server::serve::{DEFAULT_PORT, ServeOptions};

#[derive(Parser)]
#[command(
    name = "hermes-agent-server",
    version,
    about = "Relay Coding Assistant's model traffic and learn from what the sessions did"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Relay model traffic, observe the sessions and distil what they did.
    Serve(ServeArgs),
    /// Summarise what the store holds.
    Status(StoreArgs),
    /// List, print or delete learned skills.
    Skills {
        #[command(subcommand)]
        action: SkillsCommand,
        /// Where memory, skills and observations are kept.
        #[arg(long)]
        data_dir: Option<PathBuf>,
    },
    /// Show or edit the memory notes and the user profile.
    Memory {
        #[command(subcommand)]
        action: MemoryCommand,
        /// Where memory, skills and observations are kept.
        #[arg(long)]
        data_dir: Option<PathBuf>,
    },
    /// Ask a running server to distil what it observed now.
    Evolve(EvolveArgs),
}

#[derive(Debug, Args)]
struct ServeArgs {
    /// Port to listen on, on 127.0.0.1.
    #[arg(long)]
    port: Option<u16>,
    /// Address and port to listen on instead of --port; it has to be on this machine.
    #[arg(long)]
    listen: Option<SocketAddr>,
    /// Where memory, skills and observations are kept.
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// Forward requests that do not name an endpoint to this base URL.
    #[arg(long)]
    upstream: Option<String>,
    /// Add the memory notes and the user profile to the system prompt.
    #[arg(long, action = ArgAction::Set, num_args = 0..=1, default_missing_value = "on", value_parser = switch_value)]
    memory_inject: Option<bool>,
    /// Add the skills that match a session's first request to the system prompt.
    #[arg(long, action = ArgAction::Set, num_args = 0..=1, default_missing_value = "on", value_parser = switch_value)]
    skills_inject: Option<bool>,
    /// Distil observed sessions in the background.
    #[arg(long, action = ArgAction::Set, num_args = 0..=1, default_missing_value = "on", value_parser = switch_value)]
    evolve: Option<bool>,
    /// Seconds between two background distillations; 30 or more.
    #[arg(long)]
    evolve_interval: Option<u64>,
    /// The model the distillation asks; by default the one the session used.
    #[arg(long)]
    distill_model: Option<String>,
    /// Days observations are kept.
    #[arg(long)]
    retention_days: Option<u64>,
}

#[derive(Debug, Args)]
struct StoreArgs {
    /// Where memory, skills and observations are kept.
    #[arg(long)]
    data_dir: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct EvolveArgs {
    /// The address of the running server.
    #[arg(long, default_value = "http://127.0.0.1:8001")]
    url: String,
}

async fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Command::Serve(args) => {
            let listen = match (args.listen, args.port) {
                (Some(listen), _) => listen,
                (None, Some(port)) => SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
                (None, None) => SocketAddr::from((Ipv4Addr::LOCALHOST, DEFAULT_PORT)),
            };
            server::serve::run(ServeOptions {
                listen,
                data_dir: data_dir_or_default(args.data_dir),
                upstream: args.upstream,
                memory_inject: args.memory_inject,
                skills_inject: args.skills_inject,
                evolve: args.evolve,
                evolve_interval_s: args.evolve_interval,
                distill_model: args.distill_model,
                observation_retention_days: args.retention_days,
            })
            .await
        }
        Command::Status(args) => server::cli::status(&data_dir_or_default(args.data_dir)),
        Command::Skills { action, data_dir } => {
            server::cli::skills(&action, &data_dir_or_default(data_dir))
        }
        Command::Memory { action, data_dir } => {
            server::cli::memory(&action, &data_dir_or_default(data_dir))
        }
        Command::Evolve(args) => server::cli::evolve(&args.url).await,
    }
}

fn switch_value(value: &str) -> Result<bool, String> {
    server::settings::parse_switch(value).ok_or_else(|| format!("{value:?} is not on or off"))
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hermes-agent-server: {error}");
            ExitCode::FAILURE
        }
    }
}

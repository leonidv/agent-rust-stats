mod config;
mod metrics;
mod output;
mod project;

use clap::{Args, Parser, Subcommand};
use config::Rules;
use project::Project;
use std::{
    error::Error,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    version,
    about = "Report Rust source metrics in TOON or check project thresholds"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Scope {
    /// Rust file or directory (default: entire Cargo workspace)
    path: Option<PathBuf>,
    /// Rules configuration (default for check: rust-stats.toml in the workspace root)
    #[arg(long)]
    config: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Show metrics for every selected entity
    Report {
        #[command(flatten)]
        scope: Scope,
        #[arg(long, value_parser = ["file", "function"])]
        entity: Option<String>,
    },
    /// Show only entities that exceed configured thresholds
    Check {
        #[command(flatten)]
        scope: Scope,
        /// Comma-separated list of rules (default: all configured)
        #[arg(long, value_delimiter = ',')]
        rule: Vec<String>,
    },
}

fn run(command: Command) -> Result<u8, Box<dyn Error>> {
    let project = Project::discover()?;
    let (text, found) = match command {
        Command::Report { scope, entity } => {
            if let Some(config) = &scope.config {
                Rules::validate_file(config)?;
            }
            let files = project.analyze(scope.path.as_deref())?;
            let single = scope
                .path
                .as_ref()
                .filter(|p| p.is_file())
                .and_then(|_| files.first())
                .map(|f| f.path.as_str());
            (output::report(&files, single, entity.as_deref()), false)
        }
        Command::Check { scope, rule } => {
            let config = scope
                .config
                .unwrap_or_else(|| project.root.join("rust-stats.toml"));
            let rules = Rules::load(&config, &rule)?;
            let files = project.analyze(scope.path.as_deref())?;
            output::check(&files, &rules)
        }
    };
    io::stdout().lock().write_all(text.as_bytes())?;
    Ok(u8::from(found))
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("agent-rust-stats: {error}");
            ExitCode::from(2)
        }
    }
}

mod config;
mod metrics;
mod output;
mod project;

use clap::{Args, Parser, Subcommand};
use config::Rules;
use project::Project;
use std::{
    error::Error,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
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
    /// Configuration (default: rust-stats.toml in the workspace root)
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
    /// Create a starter config and install the agent skill in the current directory
    Init {
        /// Replace existing files, keeping their previous contents in .bak files
        #[arg(long)]
        force: bool,
    },
}

fn run(command: Command) -> Result<u8, Box<dyn Error>> {
    if let Command::Init { force } = command {
        initialize(force)?;
        return Ok(0);
    }

    let project = Project::discover()?;
    let (text, found) = match command {
        Command::Report { scope, entity } => {
            let rules = match scope.config {
                Some(config) => Rules::read(&config, false)?,
                None => Rules::read(&project.root.join("rust-stats.toml"), true)?,
            };
            let files = project.analyze(scope.path.as_deref(), rules.count_try_operator)?;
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
            let files = project.analyze(scope.path.as_deref(), rules.count_try_operator)?;
            output::check(&files, &rules)
        }
        Command::Init { .. } => unreachable!("init is handled before project discovery"),
    };
    io::stdout().lock().write_all(text.as_bytes())?;
    Ok(u8::from(found))
}

fn initialize(force: bool) -> Result<(), Box<dyn Error>> {
    const CONFIG: &str = include_str!("../examples/rust-stats.toml");
    const SKILL: &str = include_str!("../.agents/skills/agent-rust-stats/SKILL.md");

    let cwd = std::env::current_dir()?;
    let config_path = cwd.join("rust-stats.toml");
    let skill_path = cwd.join(".agents/skills/agent-rust-stats/SKILL.md");

    let config_backup = init_backup(&config_path, force)?;
    let skill_backup = init_backup(&skill_path, force)?;
    fs::create_dir_all(skill_path.parent().expect("skill path has a parent"))?;

    install_init_file(&config_path, config_backup.as_deref(), CONFIG)?;
    if let Err(error) = install_init_file(&skill_path, skill_backup.as_deref(), SKILL) {
        if config_backup.is_none() {
            let _ = fs::remove_file(&config_path);
        }
        return Err(error);
    }

    for (path, backup) in [(&config_path, config_backup), (&skill_path, skill_backup)] {
        if let Some(backup) = backup {
            println!("Updated {} (backup: {})", path.display(), backup.display());
        } else {
            println!("Created {}", path.display());
        }
    }
    Ok(())
}

fn init_backup(path: &Path, force: bool) -> Result<Option<PathBuf>, Box<dyn Error>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{}: {error}", path.display()).into()),
    };
    if !force {
        return Err(format!(
            "refusing to overwrite {}; use --force to replace it",
            path.display()
        )
        .into());
    }
    if !metadata.is_file() {
        return Err(format!("refusing to overwrite non-regular file {}", path.display()).into());
    }
    let mut backup = path.as_os_str().to_os_string();
    backup.push(".bak");
    let backup = PathBuf::from(backup);
    match fs::symlink_metadata(&backup) {
        Ok(metadata) if metadata.is_dir() => {
            return Err(format!(
                "refusing to overwrite backup directory {}",
                backup.display()
            )
            .into());
        }
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(format!("{}: {error}", backup.display()).into());
        }
        _ => {}
    }
    Ok(Some(backup))
}

fn install_init_file(
    path: &Path,
    backup: Option<&Path>,
    contents: &str,
) -> Result<(), Box<dyn Error>> {
    if let Some(backup) = backup {
        fs::rename(path, backup).map_err(|error| {
            format!(
                "could not back up {} to {}: {error}",
                path.display(),
                backup.display()
            )
        })?;
    }
    let result = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| {
            let result = file.write_all(contents.as_bytes());
            if result.is_err() {
                drop(file);
                let _ = fs::remove_file(path);
            }
            result
        });
    result.map_err(|error| match backup {
        Some(backup) => format!(
            "could not write {}: {error}; original saved at {}",
            path.display(),
            backup.display()
        )
        .into(),
        None => format!("could not write {}: {error}", path.display()).into(),
    })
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

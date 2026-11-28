use clap::{CommandFactory, Parser, Subcommand};
use scopediff::{diff, report, scope, session, snapshot};
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "scopediff",
    version,
    about = "Local-first verification of project file changes"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}
#[derive(Subcommand, Debug)]
enum Command {
    /// Create a baseline; with no --allow, every change is out of scope
    Start {
        #[arg(long = "allow", value_name = "PATH")]
        allow: Vec<String>,
    },
    /// Compare the working tree to the saved baseline
    Check {
        #[arg(long)]
        json: bool,
    },
    /// Show the active baseline configuration
    Status,
    /// Delete ScopeDiff's baseline only
    Reset {
        #[arg(long)]
        yes: bool,
    },
}
fn main() -> ExitCode {
    let cli = Cli::parse();
    let root = match std::env::current_dir() {
        Ok(path) => path,
        Err(error) => return fail(error),
    };
    match cli.command {
        Some(Command::Start { allow }) => match scope::parse_allowed(&root, &allow)
            .and_then(|paths| session::start(&root, paths))
        {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(e),
        },
        Some(Command::Check { json }) => match check(&root, json) {
            Ok(true) => ExitCode::from(3),
            Ok(false) => ExitCode::SUCCESS,
            Err(e) => fail(e),
        },
        Some(Command::Status) => match session::status(&root) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(e),
        },
        Some(Command::Reset { yes }) => match session::reset(&root, yes) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(e),
        },
        None => {
            println!("{}", Cli::command().render_long_help());
            ExitCode::SUCCESS
        }
    }
}
fn check(root: &std::path::Path, json: bool) -> scopediff::Result<bool> {
    let baseline = snapshot::Snapshot::load(root)?;
    let current = snapshot::Snapshot::create(root, baseline.allowed_scopes.clone())?;
    let report = report::Report::new(diff::compare(&baseline, &current)?, baseline.allowed_scopes);
    if json {
        println!("{}", report.to_json()?);
    } else {
        report.print_text();
    }
    Ok(report.has_out_of_scope())
}
fn fail(error: impl std::fmt::Display) -> ExitCode {
    eprintln!("Error: {error}");
    ExitCode::from(1)
}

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
        /// Store eligible source text locally; snapshots may contain confidential code
        #[arg(long)]
        capture_content: bool,
        /// Maximum raw bytes per captured file (default 1 MiB, maximum 4 MiB)
        #[arg(long, requires = "capture_content")]
        max_file_bytes: Option<u64>,
        /// Maximum total raw bytes captured (default 50 MiB, maximum 64 MiB)
        #[arg(long, requires = "capture_content")]
        max_total_bytes: Option<u64>,
    },
    /// Compare the working tree to the saved baseline
    Check {
        #[arg(long)]
        json: bool,
        /// Show bounded line-level differences when content is available
        #[arg(long)]
        diff: bool,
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
        Some(Command::Start {
            allow,
            capture_content,
            max_file_bytes,
            max_total_bytes,
        }) => match scope::parse_allowed(&root, &allow).and_then(|paths| {
            session::start(
                &root,
                paths,
                capture_content.then(|| scopediff::content::CaptureConfig {
                    max_file_bytes: max_file_bytes.unwrap_or(scopediff::content::DEFAULT_FILE),
                    max_total_bytes: max_total_bytes.unwrap_or(scopediff::content::DEFAULT_TOTAL),
                }),
            )
        }) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(e),
        },
        Some(Command::Check { json, diff }) => match check(&root, json, diff) {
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
fn check(root: &std::path::Path, json: bool, details: bool) -> scopediff::Result<bool> {
    let baseline = snapshot::Snapshot::load(root)?;
    let current = snapshot::Snapshot::create(root, baseline.allowed_scopes.clone())?;
    let mut report = report::Report::new(
        diff::compare(&baseline, &current)?,
        baseline.allowed_scopes.clone(),
    );
    if details {
        report.add_details(root, &baseline, &current)?;
    }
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

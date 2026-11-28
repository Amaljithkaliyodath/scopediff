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
        /// Named session (omit for the default session)
        #[arg(long)]
        name: Option<String>,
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
        name: Option<String>,
        #[arg(long)]
        json: bool,
        /// Show bounded line-level differences when content is available
        #[arg(long)]
        diff: bool,
    },
    /// Show the active baseline configuration
    Status {
        #[arg(long)]
        name: Option<String>,
    },
    /// Delete ScopeDiff's baseline only
    Reset {
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// List active sessions
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show or clear verification history
    History {
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        json: bool,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        clear: bool,
        #[arg(long, requires = "clear")]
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
            name,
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
                name.as_deref(),
            )
        }) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(e),
        },
        Some(Command::Check { json, diff, name }) => {
            match check(&root, json, diff, name.as_deref()) {
                Ok(true) => ExitCode::from(3),
                Ok(false) => ExitCode::SUCCESS,
                Err(e) => fail(e),
            }
        }
        Some(Command::Status { name }) => match session::status(&root, name.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(e),
        },
        Some(Command::Reset { yes, name }) => match session::reset(&root, yes, name.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(e),
        },
        Some(Command::List { json }) => match session::list(&root, json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(e),
        },
        Some(Command::History {
            name,
            json,
            limit,
            clear,
            yes,
        }) => match if clear {
            if name.is_some() || json {
                Err("history --clear cannot be combined with --name or --json".into())
            } else {
                scopediff::history::clear(&root, yes)
            }
        } else {
            scopediff::history::show(&root, name.as_deref(), limit, json)
        } {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(e),
        },
        None => {
            println!("{}", Cli::command().render_long_help());
            ExitCode::SUCCESS
        }
    }
}
fn check(
    root: &std::path::Path,
    json: bool,
    details: bool,
    name: Option<&str>,
) -> scopediff::Result<bool> {
    if let Some(name) = name {
        scopediff::session_name::validate(name)?;
    }
    scopediff::storage::load(root, name)?;
    let baseline = {
        let _guard = scopediff::storage::lock(root)?;
        scopediff::storage::load(root, name)?
    };
    let current = snapshot::Snapshot::create(root, baseline.allowed_scopes.clone())?;
    let mut report = report::Report::new(
        diff::compare(&baseline, &current)?,
        baseline.allowed_scopes.clone(),
    );
    if details {
        report.add_details(root, &baseline, &current)?;
    }
    let record = scopediff::history::Record::new(
        name.unwrap_or("default"),
        baseline.created_at_unix_seconds,
        report.total_changes,
        report.out_of_scope_changes,
    );
    if let Err(error) = record.and_then(|r| scopediff::history::append(root, r)) {
        eprintln!("Warning: could not record verification history: {error}");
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

use rmcp::{
    Json, ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{ServerCapabilities, ServerConfig},
    schemars, tool, tool_handler, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    path::{Component, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command};

#[derive(Clone)]
struct Server {
    root: PathBuf,
    cli: PathBuf,
    allow_diff: bool,
    allow_reset: bool,
    tool_router: ToolRouter<Self>,
}
#[derive(Deserialize, schemars::JsonSchema)]
struct Session {
    name: Option<String>,
}
#[derive(Deserialize, schemars::JsonSchema)]
struct Start {
    name: Option<String>,
    allow: Vec<String>,
    capture_content: Option<bool>,
    git: Option<bool>,
}
#[derive(Deserialize, schemars::JsonSchema)]
struct Check {
    name: Option<String>,
    git: Option<bool>,
}
#[derive(Deserialize, schemars::JsonSchema)]
struct Reset {
    name: Option<String>,
    confirm: bool,
}
#[derive(Deserialize, schemars::JsonSchema)]
struct History {
    name: Option<String>,
    limit: Option<usize>,
}

impl Server {
    fn named(name: Option<String>) -> Result<Vec<String>, String> {
        if let Some(name) = name {
            scopediff::session_name::validate(&name).map_err(|e| e.to_string())?;
            Ok(vec!["--name".into(), name])
        } else {
            Ok(vec![])
        }
    }
    fn validate_path(&self, path: &str) -> Result<(), String> {
        let path = path.strip_suffix('/').unwrap_or(path);
        if path.len() > 4096
            || !scopediff::scope::valid_stored_path(path)
            || PathBuf::from(path)
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err("path must be a relative workspace path".into());
        }
        let mut current = self.root.clone();
        for component in PathBuf::from(path).components() {
            current.push(component.as_os_str());
            match std::fs::symlink_metadata(&current) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        return Err("linked paths are not permitted".into());
                    }
                    #[cfg(windows)]
                    {
                        use std::os::windows::fs::MetadataExt;
                        if meta.file_attributes() & 0x400 != 0 {
                            return Err("reparse paths are not permitted".into());
                        }
                    }
                    if !current
                        .canonicalize()
                        .map_err(|e| e.to_string())?
                        .starts_with(&self.root)
                    {
                        return Err("path escapes workspace".into());
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(())
    }
    async fn run(&self, args: Vec<String>, json_output: bool) -> Result<Json<Value>, String> {
        let mut child = Command::new(&self.cli)
            .args(&args)
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("cannot run ScopeDiff: {e}"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or("stdout unavailable")?
            .take(2 * 1024 * 1024 + 1);
        let mut stderr = child.stderr.take().ok_or("stderr unavailable")?.take(65537);
        let mut out = Vec::new();
        let mut err = Vec::new();
        let (status, _, _) = tokio::time::timeout(Duration::from_secs(30), async {
            tokio::try_join!(
                child.wait(),
                stdout.read_to_end(&mut out),
                stderr.read_to_end(&mut err)
            )
        })
        .await
        .map_err(|_| "ScopeDiff timed out")?
        .map_err(|e| e.to_string())?;
        if out.len() > 2 * 1024 * 1024 || err.len() > 65536 {
            return Err("ScopeDiff response exceeds limit".into());
        }
        let code = status.code().ok_or("ScopeDiff terminated")?;
        if code != 0 && code != 3 {
            return Err(format!(
                "ScopeDiff error: {}",
                String::from_utf8_lossy(&err)
            ));
        }
        let mut data: Value = if json_output {
            serde_json::from_slice(&out).map_err(|e| format!("invalid ScopeDiff JSON: {e}"))?
        } else {
            json!({"message":String::from_utf8_lossy(&out)})
        };
        if let Some(changes) = data.get_mut("changes").and_then(Value::as_array_mut) {
            let original = changes.len();
            changes.retain(|change| {
                !change
                    .get("path")
                    .and_then(Value::as_str)
                    .is_some_and(scopediff::content::sensitive)
            });
            let removed = original - changes.len();
            if removed > 0 {
                data["redacted_sensitive_changes"] = json!(removed);
            }
        }
        Ok(Json(
            json!({"exit_code":code,"result":data,"warning":String::from_utf8_lossy(&err)}),
        ))
    }
}

#[tool_router]
impl Server {
    #[tool(description = "Start a session in the configured trusted workspace")]
    async fn start_session(
        &self,
        Parameters(input): Parameters<Start>,
    ) -> Result<Json<Value>, String> {
        if input.allow.len() > 128 {
            return Err("too many allowed paths".into());
        }
        let mut args = vec!["start".into()];
        args.extend(Self::named(input.name)?);
        for path in input.allow {
            self.validate_path(&path)?;
            args.extend(["--allow".into(), path]);
        }
        if input.capture_content.unwrap_or(false) {
            if !self.allow_diff {
                return Err("content capture requires --allow-diffs".into());
            }
            args.push("--capture-content".into());
        }
        if input.git.unwrap_or(false) {
            args.push("--git".into());
        }
        self.run(args, false).await
    }
    #[tool(description = "Verify scope without disclosing source content")]
    async fn check_scope(
        &self,
        Parameters(input): Parameters<Check>,
    ) -> Result<Json<Value>, String> {
        let mut args = vec!["check".into(), "--json".into()];
        args.extend(Self::named(input.name)?);
        if input.git.unwrap_or(false) {
            args.push("--git".into());
        }
        self.run(args, true).await
    }
    #[tool(description = "Retrieve session status")]
    async fn get_session_status(
        &self,
        Parameters(input): Parameters<Session>,
    ) -> Result<Json<Value>, String> {
        let name = input.name;
        if let Some(name) = &name {
            scopediff::session_name::validate(name).map_err(|e| e.to_string())?;
        }
        let baseline =
            scopediff::storage::load(&self.root, name.as_deref()).map_err(|e| e.to_string())?;
        let scopes: Vec<_> = baseline
            .allowed_scopes
            .iter()
            .filter(|scope| !scopediff::content::sensitive(&scope.path))
            .map(|scope| json!({"path":scope.path,"directory":scope.directory}))
            .collect();
        Ok(Json(
            json!({"session":name.unwrap_or_else(||"default".into()),"file_count":baseline.file_count,"created_at_unix_seconds":baseline.created_at_unix_seconds,"content_capture":baseline.capture.is_some(),"allowed_scopes":scopes}),
        ))
    }
    #[tool(description = "List sessions")]
    async fn list_sessions(&self) -> Result<Json<Value>, String> {
        self.run(vec!["list".into(), "--json".into()], true).await
    }
    #[tool(description = "Get detailed differences when explicitly enabled")]
    async fn get_diff(&self, Parameters(input): Parameters<Check>) -> Result<Json<Value>, String> {
        if !self.allow_diff {
            return Err("source disclosure is disabled; start server with --allow-diffs".into());
        }
        let mut args = vec!["check".into(), "--json".into(), "--diff".into()];
        args.extend(Self::named(input.name)?);
        if input.git.unwrap_or(false) {
            args.push("--git".into());
        }
        self.run(args, true).await
    }
    #[tool(description = "Retrieve bounded verification history")]
    async fn get_history(
        &self,
        Parameters(input): Parameters<History>,
    ) -> Result<Json<Value>, String> {
        let limit = input.limit.unwrap_or(20);
        if !(1..=500).contains(&limit) {
            return Err("limit must be between 1 and 500".into());
        }
        let mut args = vec![
            "history".into(),
            "--json".into(),
            "--limit".into(),
            limit.to_string(),
        ];
        args.extend(Self::named(input.name)?);
        self.run(args, true).await
    }
    #[tool(description = "Reset a session only when enabled and explicitly confirmed")]
    async fn reset_session(
        &self,
        Parameters(input): Parameters<Reset>,
    ) -> Result<Json<Value>, String> {
        if !self.allow_reset || !input.confirm {
            return Err("reset requires --allow-reset and confirm=true".into());
        }
        let mut args = vec!["reset".into(), "--yes".into()];
        args.extend(Self::named(input.name)?);
        self.run(args, false).await
    }
}
#[tool_handler(router = self.tool_router)]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions("ScopeDiff operates only in its configured trusted workspace.")
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut root = None;
    let mut allow_diff = false;
    let mut allow_reset = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                println!("Usage: scopediff-mcp --workspace PATH [--allow-diffs] [--allow-reset]");
                return Ok(());
            }
            "--workspace" => {
                i += 1;
                root = Some(args.get(i).ok_or("--workspace requires a path")?.clone());
            }
            "--allow-diffs" => allow_diff = true,
            "--allow-reset" => allow_reset = true,
            _ => {
                return Err(
                    "usage: scopediff-mcp --workspace PATH [--allow-diffs] [--allow-reset]".into(),
                );
            }
        }
        i += 1;
    }
    let root = PathBuf::from(root.ok_or("--workspace is required")?).canonicalize()?;
    if !root.is_dir() {
        return Err("workspace must be a directory".into());
    }
    let cli = std::env::current_exe()?.with_file_name(if cfg!(windows) {
        "scopediff.exe"
    } else {
        "scopediff"
    });
    let server = Server {
        root,
        cli,
        allow_diff,
        allow_reset,
        tool_router: Server::tool_router(),
    };
    let transport =
        rmcp::transport::async_rw::AsyncRwTransport::new(tokio::io::stdin(), tokio::io::stdout())
            .with_max_line_length(1024 * 1024);
    server.serve(transport).await?.waiting().await?;
    Ok(())
}

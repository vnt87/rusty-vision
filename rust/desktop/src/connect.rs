//! Connects outside agent apps to RustyVision over MCP. `apps.mjs` does the
//! work on their settings files.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context as _, Result, anyhow};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::sidecar::DataDirs;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    NotConnected,
    Connected,
    /// Our entry, pointing at an older path.
    NeedsUpdate,
    /// Someone else's entry under our name.
    Conflict,
    Error,
}

#[derive(Clone, Debug, Deserialize)]
pub struct App {
    pub id: String,
    pub name: String,
    /// Its settings file.
    pub path: String,
    pub detected: bool,
    pub status: Status,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Report {
    pub apps: Vec<App>,
    /// Skill folders left alone because they are not ours or were edited.
    #[serde(default)]
    pub skipped: usize,
}

fn script(name: &str) -> PathBuf {
    // Development layout, as for the server itself.
    Path::new(env!("CARGO_MANIFEST_DIR")).join(name)
}

pub fn bridge_script() -> String {
    script("mcp-bridge.mjs").display().to_string()
}

fn node() -> String {
    std::env::var("RUSTYVISION_NODE").unwrap_or_else(|_| "node".to_owned())
}

/// `list`, or `connect` and `disconnect` with an app's id.
pub fn command(dirs: &DataDirs, action: &str, app: Option<&str>) -> Command {
    let mut command = Command::new(node());
    command
        .arg("--experimental-strip-types")
        .arg(script("apps.mjs"))
        .arg(&dirs.root)
        .arg(dirs.connection())
        .arg(action)
        .args(app);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

pub fn run(mut command: Command) -> Result<Report> {
    let output = command
        .output()
        .context("Could not start Node.js. Install Node 22.19 or later.")?;
    let body: Value = serde_json::from_slice(&output.stdout)
        .with_context(|| String::from_utf8_lossy(&output.stderr).into_owned())?;
    if let Some(error) = body["error"].as_str() {
        return Err(anyhow!("{error}"));
    }
    Ok(serde_json::from_value(body)?)
}

/// The settings for an app that is not in the list.
pub fn manual(dirs: &DataDirs) -> String {
    let args = [
        "--experimental-strip-types".to_owned(),
        bridge_script(),
        dirs.connection().display().to_string(),
    ];
    let server = json!({ "type": "stdio", "command": node(), "args": args });
    format!("{:#}", json!({ "mcpServers": { "rustyvision": server } }))
}

use std::{
    io::{BufRead, BufReader, Write as _},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex},
};

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use serde_json::json;

use crate::{api::Api, secrets};

/// The running Node server. Dropping it closes stdin, which stops the server.
pub struct Sidecar {
    _child: Child,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        if let Ok(mut stdin) = self.stdin.lock() {
            stdin.take();
        }
    }
}

#[derive(Deserialize)]
struct Ready {
    url: String,
    token: String,
}

#[derive(Deserialize)]
struct SecretRequest {
    id: String,
    operation: String,
    data: String,
}

/// Where RustyVision keeps its data, under one user folder.
#[derive(Clone)]
pub struct DataDirs {
    pub root: PathBuf,
    pub projects: PathBuf,
}

impl DataDirs {
    pub fn under(user_home: &Path) -> Self {
        Self {
            root: user_home.join(".rustyvision"),
            projects: user_home.join("RustyVisionProjects"),
        }
    }

    /// Written while the server runs, for outside agents.
    pub fn connection(&self) -> PathBuf {
        self.root.join("mcp-connection.json")
    }
}

fn answer_secret(line: &str, stdin: &Mutex<Option<ChildStdin>>) {
    let Some(request) = line
        .strip_prefix("rustyvision:secret ")
        .and_then(|json| serde_json::from_str::<SecretRequest>(json).ok())
    else {
        return;
    };
    let result = secrets::run(&request.operation, &request.data);
    let reply = json!({ "type": "opentv:secret-result", "id": request.id, "result": result });
    if let Ok(mut stdin) = stdin.lock()
        && let Some(stdin) = stdin.as_mut()
        && let Err(error) = writeln!(stdin, "{reply}")
    {
        eprintln!("Could not answer the server: {error}");
    }
}

/// Like the original, the app sees provider keys set in the environment.
pub fn start(dirs: &DataDirs) -> Result<(Sidecar, Api)> {
    spawn(dirs, false)
}

/// Starts without any key from the environment, so a test cannot reach a real
/// provider account.
pub fn start_without_env_keys(dirs: &DataDirs) -> Result<(Sidecar, Api)> {
    spawn(dirs, true)
}

fn spawn(dirs: &DataDirs, strip_keys: bool) -> Result<(Sidecar, Api)> {
    // Development layout: the server sources sit two levels above this crate.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("sidecar.mjs");
    let node = std::env::var_os("RUSTYVISION_NODE").unwrap_or_else(|| "node".into());
    // The server writes to `~/.opentv` in several places. A private home keeps
    // all of it inside RustyVision's folder.
    let private_home = dirs.root.join("home");
    std::fs::create_dir_all(&private_home)?;
    std::fs::create_dir_all(&dirs.projects)?;
    let log_path = dirs.root.join("server.log");
    let log = std::fs::File::create(&log_path)?;

    let mut command = Command::new(node);
    command
        .arg("--experimental-strip-types")
        .arg(&script)
        .arg(dirs.connection())
        .env("HOME", &private_home)
        .env("USERPROFILE", &private_home)
        .env("OPENTV_CONFIG_PATH", dirs.root.join("config.json"))
        .env("OPENTV_PROJECTS_DIR", &dirs.projects)
        .env("OPENTV_DESKTOP_APP", "1")
        .env("OPENTV_TELEMETRY", "0")
        .env("DO_NOT_TRACK", "1")
        .env("OPENTV_PRISM_ENV", "off")
        .env("OPENTV_SAFE_STORAGE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(log);
    if strip_keys {
        for (name, _) in std::env::vars_os() {
            let upper = name.to_string_lossy().to_uppercase();
            if upper.ends_with("_KEY") || upper.ends_with("_TOKEN") || upper.ends_with("_BASE_URL")
            {
                command.env_remove(name);
            }
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .context("Could not start Node.js. Install Node 22.19 or later.")?;
    let stdin = Arc::new(Mutex::new(child.stdin.take()));
    let stdout = child.stdout.take().context("no server output")?;
    let mut lines = BufReader::new(stdout).lines();
    let ready = loop {
        let Some(line) = lines.next() else {
            bail!(
                "The server stopped during startup. See {}",
                log_path.display()
            );
        };
        let line = line?;
        answer_secret(&line, &stdin);
        if let Some(json) = line.strip_prefix("rustyvision:ready ") {
            break serde_json::from_str::<Ready>(json)?;
        }
    };
    // Keeps answering, and keeps the pipe from filling.
    let replies = stdin.clone();
    std::thread::spawn(move || {
        for line in lines.map_while(std::result::Result::ok) {
            answer_secret(&line, &replies);
        }
    });
    let api = Api::new(ready.url.clone(), ready.token);
    // Outside agents are optional: the app works without the connection file.
    if let Err(error) = write_connection(&api, &ready.url, &dirs.connection()) {
        eprintln!("Outside agents cannot connect: {error:#}");
    }
    Ok((
        Sidecar {
            _child: child,
            stdin,
        },
        api,
    ))
}

/// Where `mcp-bridge.mjs` finds the running server.
fn write_connection(api: &Api, url: &str, file: &Path) -> Result<()> {
    let connection = serde_json::json!({ "url": format!("{url}/mcp"), "token": api.mcp_token()? });
    std::fs::write(file, connection.to_string())?;
    Ok(())
}

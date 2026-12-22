//! Connects agent apps inside a temporary home. Needs Node and the repository's
//! `node_modules`. The real home folder is never read or written.

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustyvision::{
    connect::{self, Report, Status},
    sidecar::DataDirs,
};

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("rustyvision-apps-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }

    fn try_run(&self, action: &str, app: Option<&str>) -> anyhow::Result<Report> {
        let mut command = connect::command(&DataDirs::under(&self.0), action, app);
        command
            .env("HOME", &self.0)
            .env("USERPROFILE", &self.0)
            .env("APPDATA", self.0.join("Roaming"))
            .env("LOCALAPPDATA", self.0.join("Local"))
            .env("ProgramFiles", self.0.join("Programs"))
            .env("ProgramW6432", self.0.join("Programs"))
            .env("PATH", "");
        for name in [
            "CLAUDE_CONFIG_DIR",
            "CLAUDE_DESKTOP_CONFIG_DIR",
            "CLAUDE_DESKTOP_CONFIG_FILE",
            "CODEX_HOME",
            "CURSOR_CONFIG_DIR",
            "AGY_CONFIG_DIR",
            "OPENCODE_CONFIG",
            "OPENCODE_CONFIG_DIR",
            "XDG_CONFIG_HOME",
            "HERMES_HOME",
        ] {
            command.env_remove(name);
        }
        connect::run(command)
    }

    fn run(&self, action: &str, app: Option<&str>) -> Report {
        self.try_run(action, app).unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn status(report: &Report, id: &str) -> Status {
    report.apps.iter().find(|a| a.id == id).unwrap().status
}

fn detected(report: &Report) -> Vec<&str> {
    let found = report.apps.iter().filter(|a| a.detected);
    found.map(|a| a.id.as_str()).collect()
}

const SKILL: &str = ".claude/skills/opentv-director/SKILL.md";

#[test]
fn an_empty_home_has_no_apps() {
    let home = Home::new("empty");
    assert_eq!(detected(&home.run("list", None)), [""; 0]);
    assert!(home.try_run("connect", Some("claude")).is_err());
    assert!(!home.0.join(".claude.json").exists());
}

#[test]
fn connecting_keeps_other_settings_and_disconnecting_undoes_it() {
    let home = Home::new("round");
    home.write(
        ".claude.json",
        r#"{ "theme": "dark", "mcpServers": { "other": { "command": "x" } } }"#,
    );
    home.write(".codex/config.toml", "# mine\nmodel = \"m\"\n");
    home.write(
        "Roaming/Code/User/mcp.json",
        "{\n  // mine\n  \"servers\": {}\n}\n",
    );
    let found = home.run("list", None);
    assert_eq!(detected(&found), ["claude", "codex", "vscode"]);
    assert_eq!(status(&found, "claude"), Status::NotConnected);

    for app in ["claude", "codex", "vscode"] {
        let report = home.run("connect", Some(app));
        assert_eq!(status(&report, app), Status::Connected, "{app}");
    }
    let claude: serde_json::Value = serde_json::from_str(&home.read(".claude.json")).unwrap();
    assert_eq!(claude["theme"], "dark");
    assert_eq!(claude["mcpServers"]["other"]["command"], "x");
    assert_eq!(claude["mcpServers"]["rustyvision"]["type"], "stdio");
    let codex = home.read(".codex/config.toml");
    assert!(codex.starts_with("# mine\nmodel = \"m\"\n"), "{codex}");
    assert!(codex.contains("rustyvision"), "{codex}");
    assert!(home.read("Roaming/Code/User/mcp.json").contains("// mine"));
    assert!(home.0.join(SKILL).is_file());
    assert!(
        home.0
            .join(".agents/skills/opentv-director/SKILL.md")
            .is_file()
    );

    let before = home.read(".claude.json");
    assert_eq!(home.run("connect", Some("claude")).skipped, 0);
    assert_eq!(home.read(".claude.json"), before);

    let edited = ".claude/skills/opentv-short-drama/SKILL.md";
    home.write(edited, "my own notes");
    for app in ["claude", "codex", "vscode"] {
        let report = home.run("disconnect", Some(app));
        assert_eq!(status(&report, app), Status::NotConnected, "{app}");
        // Codex and VS Code share a skills folder until both are gone.
        let shared = home.0.join(".agents/skills/opentv-director/SKILL.md");
        assert_eq!(shared.is_file(), app != "vscode", "{app}");
    }
    assert!(!home.read(".claude.json").contains("rustyvision"));
    assert!(home.read(".claude.json").contains("other"));
    assert!(!home.0.join(SKILL).exists());
    assert_eq!(home.read(edited), "my own notes");
}

#[test]
fn an_old_entry_is_updated_and_foreign_or_broken_settings_are_left_alone() {
    let home = Home::new("careful");
    let old = r#"{"mcpServers":{"rustyvision":{"command":"node","args":["C:/old/mcp-bridge.mjs"],"env":{"A":"1"}}}}"#;
    let foreign = r#"{"mcpServers":{"rustyvision":{"command":"other"}}}"#;
    home.write(".claude.json", old);
    home.write(".cursor/mcp.json", foreign);
    home.write("Roaming/Claude/claude_desktop_config.json", "{ broken");
    home.write(SKILL, "someone else's");

    let found = home.run("list", None);
    assert_eq!(status(&found, "claude"), Status::NeedsUpdate);
    assert_eq!(status(&found, "cursor"), Status::Conflict);
    assert_eq!(status(&found, "claude-desktop"), Status::Error);

    assert!(home.try_run("connect", Some("cursor")).is_err());
    assert!(home.try_run("connect", Some("claude-desktop")).is_err());
    assert_eq!(home.read(".cursor/mcp.json"), foreign);
    assert_eq!(
        home.read("Roaming/Claude/claude_desktop_config.json"),
        "{ broken"
    );

    let report = home.run("connect", Some("claude"));
    assert_eq!(status(&report, "claude"), Status::Connected);
    assert_eq!(report.skipped, 1);
    assert_eq!(home.read(SKILL), "someone else's");
    assert!(home.read(".claude.json").contains(r#""A":"1""#));
}

#[test]
fn claude_desktop_from_the_store_is_found() {
    let home = Home::new("store");
    let file = "Local/Packages/Claude_abc/LocalCache/Roaming/Claude/claude_desktop_config.json";
    home.write(file, "{}");
    let report = home.run("connect", Some("claude-desktop"));
    assert_eq!(status(&report, "claude-desktop"), Status::Connected);
    assert!(home.read(file).contains("rustyvision"));
    assert!(!Path::new(&home.0.join("Roaming/Claude")).exists());
}

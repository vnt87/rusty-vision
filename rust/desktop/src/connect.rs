//! What to paste into an outside agent so it can use RustyVision over MCP.

use std::path::Path;

use serde_json::{Value, json};

/// Each app and where its settings live.
pub const APPS: [(&str, &str); 6] = [
    ("Claude Code", "~/.claude.json"),
    ("Codex CLI", "~/.codex/config.toml"),
    ("Cursor", "~/.cursor/mcp.json"),
    (
        "Claude Desktop",
        "%APPDATA%\\Claude\\claude_desktop_config.json",
    ),
    ("VS Code", ".vscode/mcp.json"),
    ("Other", "any MCP host that runs a local command"),
];

pub fn bridge_script() -> String {
    // Development layout, as for the server itself.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("mcp-bridge.mjs");
    script.display().to_string()
}

/// The text to add to the settings of `APPS[app]`.
pub fn config(app: usize, node: &str, script: &str, connection: &Path) -> String {
    let args = [
        "--experimental-strip-types".to_owned(),
        script.to_owned(),
        connection.display().to_string(),
    ];
    let name = APPS.get(app).map_or("", |a| a.0);
    if name == "Codex CLI" {
        // TOML basic strings escape the same way as JSON strings.
        let text = |value: &str| Value::from(value).to_string();
        return format!(
            "[mcp_servers.rustyvision]\ncommand = {}\nargs = [{}]\n",
            text(node),
            args.map(|a| text(&a)).join(", ")
        );
    }
    let server = json!({ "type": "stdio", "command": node, "args": args });
    let key = if name == "VS Code" {
        "servers"
    } else {
        "mcpServers"
    };
    format!("{:#}", json!({ key: { "rustyvision": server } }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_app_gets_its_own_shape() {
        let file = Path::new(r"C:\me\mcp.json");
        let codex = config(1, "node", r"C:\bridge.mjs", file);
        assert!(codex.contains(r#"args = ["--experimental-strip-types", "C:\\bridge.mjs""#));
        let claude: Value = serde_json::from_str(&config(0, "node", "b.mjs", file)).unwrap();
        assert_eq!(claude["mcpServers"]["rustyvision"]["command"], "node");
        let code: Value = serde_json::from_str(&config(4, "node", "b.mjs", file)).unwrap();
        assert!(code["servers"]["rustyvision"].is_object());
    }
}

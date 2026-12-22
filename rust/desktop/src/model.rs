//! The server's JSON shapes. Anything the app does not edit is carried through
//! untouched, so saving a canvas never drops fields written by the server.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub type Object = Map<String, Value>;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub root_dir: PathBuf,
    /// A folder of the user's own, connected and not created by the app.
    #[serde(default)]
    pub linked_external: bool,
    /// `short-drama`, `comic-drama` or `video`.
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub aspect_ratio: String,
    #[serde(default)]
    pub active_canvas_id: Option<String>,
    #[serde(default)]
    pub canvases: Vec<CanvasSummary>,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CanvasSummary {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

impl CanvasSummary {
    /// The name as shown.
    pub fn label(&self) -> String {
        self.name.clone()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Canvas {
    pub id: String,
    pub name: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(flatten)]
    pub rest: Object,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub position: Position,
    #[serde(default)]
    pub data: Object,
    #[serde(flatten)]
    pub rest: Object,
}

impl Node {
    pub fn text(&self, key: &str) -> &str {
        self.data.get(key).and_then(Value::as_str).unwrap_or("")
    }

    pub fn number(&self, key: &str) -> Option<f64> {
        self.data.get(key).and_then(Value::as_f64)
    }

    fn asset_paths(&self, key: &str) -> Vec<String> {
        self.data
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|asset| asset.get("relativePath")?.as_str().map(str::to_owned))
            .collect()
    }

    /// Relative paths of the files this node has generated or been given.
    pub fn outputs(&self) -> Vec<String> {
        self.asset_paths("outputAssets")
    }

    pub fn inputs(&self) -> Vec<String> {
        self.asset_paths("inputAssets")
    }

    /// The output the node currently shows: the active take, else the newest.
    pub fn output(&self) -> Option<String> {
        let outputs = self.outputs();
        let active = self.number("activeTakeIndex").and_then(|index| {
            self.data
                .get("takeHistory")?
                .get(index as usize)?
                .get("outputAssets")?
                .get(0)?
                .get("relativePath")?
                .as_str()
                .map(str::to_owned)
        });
        active.or_else(|| outputs.last().cloned())
    }

    pub fn take_count(&self) -> usize {
        self.data
            .get("takeHistory")
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    }

    /// Ids of the style presets picked for one category, such as `style`.
    pub fn preset_ids(&self, category: &str) -> Vec<String> {
        self.data
            .get("presets")
            .and_then(|p| p.get(format!("{category}Ids")))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|id| id.as_str().map(str::to_owned))
            .collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub id: String,
    pub source: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_handle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_handle: Option<String>,
    #[serde(flatten)]
    pub rest: Object,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub name: String,
    pub kind: String,
    pub relative_path: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub project_name: Option<String>,
    #[serde(default)]
    pub created_at: String,
    /// The rest of the asset record, needed to attach it to a node.
    #[serde(flatten)]
    pub rest: Object,
}

impl Asset {
    pub fn path(&self, project_root: &Path) -> PathBuf {
        project_root.join(&self.relative_path)
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub enabled: bool,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub has_api_key: bool,
    #[serde(default)]
    pub key_from_environment: bool,
    #[serde(default)]
    pub credential_error: Option<String>,
    /// Models declared by hand, kept as the server wrote them.
    #[serde(default)]
    pub custom_models: Vec<Value>,
    #[serde(default)]
    pub show_all_models: bool,
}

/// The state of a provider the user signs in to.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    pub signed_in: bool,
    pub pending: bool,
    pub error: Option<String>,
    pub plan: Option<String>,
    pub credits: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub display_name: String,
    pub provider_id: String,
    pub provider_kind: String,
    pub modality: String,
    /// Left out for usable models.
    #[serde(default)]
    pub available: Option<bool>,
    #[serde(default)]
    pub supported_modes: Vec<String>,
    /// Set by the server on the model that new nodes should take.
    #[serde(default)]
    pub preferred: bool,
    #[serde(flatten)]
    pub rest: Object,
}

impl Model {
    /// The catalog puts price claims in some names, such as `H3 · 1/10 price`.
    pub fn label(&self) -> String {
        self.display_name
            .split('·')
            .map(str::trim)
            .filter(|part| {
                !part.contains("1/10")
                    && !part.to_lowercase().contains("price")
                    && !part.contains('$')
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }

    pub fn voices(&self) -> Vec<String> {
        self.rest
            .get("capabilities")
            .and_then(|c| c.get("voices"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    }

    /// What to call a voice: its name where the catalog gives one, else its id.
    pub fn voice_name(&self, id: &str) -> String {
        self.rest
            .get("capabilities")
            .and_then(|c| c.get("voiceNames"))
            .and_then(|names| names.get(id))
            .and_then(Value::as_str)
            .unwrap_or(id)
            .to_owned()
    }
}

/// What a model offers for one node.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Specs {
    pub ratios: Vec<String>,
    pub resolutions: Vec<String>,
    pub durations: Vec<f64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Job {
    pub id: String,
    pub status: String,
    #[serde(default)]
    pub progress: f64,
    #[serde(default)]
    pub error: Option<String>,
}

impl Job {
    pub fn finished(&self) -> bool {
        matches!(self.status.as_str(), "completed" | "error" | "cancelled")
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Template {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub aspect_ratio: String,
    #[serde(default)]
    pub node_count: u32,
    #[serde(default)]
    pub poster_gradient: String,
    #[serde(default)]
    pub i18n: Value,
}

/// A style, palette, composition, camera or character preset.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Material {
    pub id: String,
    pub category: String,
    pub name: String,
    #[serde(default)]
    pub name_en: Option<String>,
}

impl Material {
    pub fn label(&self) -> &str {
        if vietnamese() {
            &self.name
        } else {
            self.name_en.as_deref().unwrap_or(&self.name)
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Message {
    pub id: String,
    pub role: String,
    #[serde(default)]
    pub content: String,
    #[serde(default, rename = "toolCalls")]
    pub tool_calls: Vec<Value>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub model_id: String,
    #[serde(default)]
    pub agent_id: String,
    #[serde(default)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub approvals: Option<Vec<Approval>>,
    #[serde(default)]
    pub turn_error: Option<Value>,
    #[serde(default)]
    pub updated_at: String,
    /// Messages waiting for the agent to finish.
    #[serde(default)]
    pub queued_messages: Option<Vec<Queued>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Queued {
    pub id: String,
    #[serde(default)]
    pub content: String,
}

impl Session {
    pub fn busy(&self) -> bool {
        !matches!(self.state.as_str(), "" | "idle" | "completed" | "error")
    }
}

/// An action the agent wants to take and is waiting to be allowed.
#[derive(Clone, Debug, Deserialize)]
pub struct Approval {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub detail: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub id: String,
    pub title_en: String,
    #[serde(default)]
    pub title_vi: String,
    #[serde(default)]
    pub summary_en: String,
    #[serde(default)]
    pub summary_vi: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub starter_prompt_en: String,
    #[serde(default)]
    pub starter_prompt_vi: String,
}

fn vietnamese() -> bool {
    crate::i18n::locale() == "vi-VN"
}

/// The Vietnamese text when that is the language and the skill has one.
fn pick<'a>(vi: &'a str, en: &'a str) -> &'a str {
    if vietnamese() && !vi.is_empty() {
        vi
    } else {
        en
    }
}

impl Skill {
    pub fn title(&self) -> &str {
        pick(&self.title_vi, &self.title_en)
    }

    pub fn summary(&self) -> &str {
        pick(&self.summary_vi, &self.summary_en)
    }

    pub fn starter_prompt(&self) -> &str {
        pick(&self.starter_prompt_vi, &self.starter_prompt_en)
    }

    /// The server writes skill text for the original app: use this app's name
    /// and leave out its price claims.
    pub fn rebrand(&mut self) {
        for text in [
            &mut self.title_en,
            &mut self.summary_en,
            &mut self.starter_prompt_en,
            &mut self.title_vi,
            &mut self.summary_vi,
            &mut self.starter_prompt_vi,
        ] {
            *text = text
                .replace("OpenTV", "RustyVision")
                .replace("1/10-cost ", "")
                .replace(" giá 1/10", "")
                .replace(" H3/HappyWan,", ",")
                // One of the removed vendor's models.
                .replace("H3/HappyWan video, ", "");
        }
    }
}

//! Blocking client for the local server. Call it from a background task.

use std::{path::Path, time::Duration};

use anyhow::{Context as _, Result, anyhow};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{
    edits::Edit,
    model::{
        Account, Asset, Canvas, CanvasSummary, Job, Material, Model, Project, Provider, Session,
        Skill, Specs, Template,
    },
    story::Story,
    timeline::Timeline,
};

/// One message to the agent and the choices sent with it.
#[derive(Clone, Debug, Default)]
pub struct Turn {
    pub content: String,
    /// Ids of the nodes the user has selected.
    pub selected: Vec<String>,
    pub auto_run: bool,
    pub model: Option<String>,
    pub skills: Vec<String>,
    /// Asset records, as uploaded.
    pub attachments: Vec<Value>,
    /// `steer` or `queue`: what to do if the agent is still working.
    pub follow_up: String,
}

/// The paid vendor account. RustyVision does not offer it.
const HIDDEN_PROVIDER_KIND: &str = "opendesign-account";
const TOKEN: &str = "X-OpenTV-Token";
const LIMIT: u64 = 2 * 1024 * 1024 * 1024;

/// One thing a film check noticed.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct FilmWarning {
    pub kind: String,
    #[serde(default)]
    pub from: Option<f64>,
    #[serde(default)]
    pub to: Option<f64>,
    #[serde(default)]
    pub value: Option<f64>,
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilmReport {
    /// A picture of 36 frames, on this computer.
    pub sheet_path: std::path::PathBuf,
    #[serde(default)]
    pub loudness_lufs: Option<f64>,
    pub warnings: Vec<FilmWarning>,
}

#[derive(Clone)]
pub struct Api {
    agent: ureq::Agent,
    base: String,
    token: String,
}

#[derive(Debug)]
struct Status(u16, String);

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.1)
    }
}

impl std::error::Error for Status {}

type Response = Result<ureq::http::Response<ureq::Body>, ureq::Error>;

impl Api {
    pub fn new(base: String, token: String) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(300)))
            .http_status_as_error(false)
            // The server is on this machine. A system proxy must not see it.
            .proxy(None)
            // The server drops idle connections, and may be too busy to say so.
            .max_idle_connections(0)
            .build()
            .into();
        Self { agent, base, token }
    }

    fn url(&self, path: &str) -> String {
        format!("{}/api{path}", self.base)
    }

    fn read<T: DeserializeOwned>(response: Response, key: &str) -> Result<T> {
        let mut response = response?;
        let status = response.status().as_u16();
        let mut body: Value = response
            .body_mut()
            .with_config()
            .limit(LIMIT)
            .read_json()
            .with_context(|| format!("The server answered {status} without JSON"))?;
        if status >= 400 {
            let message = body["error"].as_str().unwrap_or("Request failed");
            return Err(Status(status, message.to_owned()).into());
        }
        let value = if key.is_empty() {
            body
        } else {
            body.get_mut(key)
                .map(Value::take)
                .ok_or_else(|| anyhow!("The server's answer has no `{key}`"))?
        };
        Ok(serde_json::from_value(value)?)
    }

    fn get<T: DeserializeOwned>(&self, path: &str, key: &str) -> Result<T> {
        let request = self.agent.get(self.url(path));
        Self::read(request.header(TOKEN, &self.token).call(), key)
    }

    fn post<T: DeserializeOwned>(&self, path: &str, body: &Value, key: &str) -> Result<T> {
        let request = self.agent.post(self.url(path));
        Self::read(request.header(TOKEN, &self.token).send_json(body), key)
    }

    fn patch<T: DeserializeOwned>(&self, path: &str, body: &Value, key: &str) -> Result<T> {
        let request = self.agent.patch(self.url(path));
        Self::read(request.header(TOKEN, &self.token).send_json(body), key)
    }

    fn delete(&self, path: &str) -> Result<()> {
        let request = self.agent.delete(self.url(path));
        Self::read::<Value>(request.header(TOKEN, &self.token).call(), "").map(drop)
    }

    fn upload<T: DeserializeOwned>(
        &self,
        path: &str,
        file: &Path,
        content_type: &str,
        key: &str,
    ) -> Result<T> {
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .context("The file name is not valid text")?;
        let bytes = std::fs::read(file)?;
        let request = self
            .agent
            .post(self.url(path))
            .query("filename", name)
            .query("wait", "1")
            .header(TOKEN, &self.token)
            .header("Content-Type", content_type);
        Self::read(request.send(&bytes[..]), key)
    }

    // Projects

    pub fn projects(&self) -> Result<Vec<Project>> {
        let mut list: Vec<Project> = self.get("/projects", "projects")?;
        list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(list)
    }

    pub fn project(&self, id: &str) -> Result<Project> {
        self.get(&format!("/projects/{id}"), "project")
    }

    pub fn create_project(&self, name: &str) -> Result<Project> {
        let mut body = json!({ "name": name });
        // New projects take the aspect ratio chosen in Settings.
        if let Some(ratio) = self.settings()?["defaultAspectRatio"].as_str() {
            body["aspectRatio"] = json!(ratio);
        }
        self.post("/projects", &body, "project")
    }

    /// Makes a project of a folder that already holds files.
    pub fn link_folder(&self, folder: &Path, name: &str) -> Result<Project> {
        let body = json!({ "name": name, "rootDir": folder });
        self.post("/projects", &body, "project")
    }

    pub fn rename_project(&self, id: &str, name: &str) -> Result<()> {
        self.patch::<Value>(&format!("/projects/{id}"), &json!({ "name": name }), "")
            .map(drop)
    }

    /// Removes the project. Its files go too, unless the folder was connected.
    pub fn delete_project(&self, project: &Project) -> Result<()> {
        let files = !project.linked_external;
        self.delete(&format!("/projects/{}?deleteFiles={files}", project.id))
    }

    /// Writes the project as a zip to `target`.
    pub fn export_project(&self, id: &str, target: &Path) -> Result<()> {
        let request = self
            .agent
            .get(self.url(&format!("/projects/{id}/export?wait=1")));
        let mut response = request.header(TOKEN, &self.token).call()?;
        if response.status().as_u16() >= 400 {
            return Self::read::<Value>(Ok(response), "").map(drop);
        }
        let mut file = std::fs::File::create(target)?;
        std::io::copy(&mut response.body_mut().as_reader(), &mut file)?;
        Ok(())
    }

    pub fn import_project(&self, zip: &Path) -> Result<()> {
        self.upload::<Value>("/projects/import", zip, "application/zip", "")
            .map(drop)
    }

    pub fn templates(&self) -> Result<Vec<Template>> {
        let path = format!("/templates?locale={}", crate::i18n::locale());
        self.get(&path, "templates")
    }

    pub fn create_from_template(&self, template: &str, name: &str) -> Result<Project> {
        self.post(
            "/projects/from-template?wait=1",
            &json!({ "templateId": template, "name": name, "locale": crate::i18n::locale() }),
            "project",
        )
    }

    // Canvases

    pub fn canvases(&self, project: &str) -> Result<Vec<CanvasSummary>> {
        self.get(&format!("/projects/{project}/canvases"), "canvases")
    }

    pub fn canvas(&self, project: &str, canvas: &str) -> Result<Canvas> {
        self.get(&format!("/projects/{project}/canvases/{canvas}"), "canvas")
    }

    pub fn create_canvas(
        &self,
        project: &str,
        name: &str,
        duplicate_of: Option<&str>,
    ) -> Result<Canvas> {
        let mut body = json!({ "name": name });
        if let Some(id) = duplicate_of {
            body["duplicateFromCanvasId"] = json!(id);
        }
        self.post(&format!("/projects/{project}/canvases"), &body, "canvas")
    }

    pub fn delete_canvas(&self, project: &str, canvas: &str) -> Result<()> {
        self.delete(&format!("/projects/{project}/canvases/{canvas}"))
    }

    fn put_canvas(&self, project: &str, canvas: &Canvas) -> Result<Canvas> {
        let mut body = serde_json::to_value(canvas)?;
        body["expectedRevision"] = json!(canvas.revision);
        let url = self.url(&format!("/projects/{project}/canvases/{}", canvas.id));
        let request = self.agent.put(url).header(TOKEN, &self.token);
        Self::read(request.send_json(&body), "canvas")
    }

    /// Writes `edits` on top of `base`. If the canvas changed on the server in
    /// the meantime, replays the edits on the newer copy.
    pub fn save_edits(&self, project: &str, base: &Canvas, edits: &[Edit]) -> Result<Canvas> {
        let mut canvas = base.clone();
        let mut conflicts = 0;
        loop {
            for edit in edits {
                edit.apply(&mut canvas);
            }
            match self.put_canvas(project, &canvas) {
                Err(error)
                    if conflicts < 3
                        && error.downcast_ref::<Status>().is_some_and(|s| s.0 == 409) =>
                {
                    conflicts += 1;
                    canvas = self.canvas(project, &base.id)?;
                }
                other => return other,
            }
        }
    }

    // Generation

    pub fn run_node(&self, project: &str, canvas: &Canvas, node: &str) -> Result<Job> {
        self.post(
            &format!(
                "/projects/{project}/canvases/{}/nodes/{node}/run",
                canvas.id
            ),
            &json!({ "expectedRevision": canvas.revision }),
            "job",
        )
    }

    /// Runs the given nodes in dependency order.
    pub fn run_nodes(&self, project: &str, canvas: &Canvas, nodes: &[String]) -> Result<Job> {
        self.post(
            &format!("/projects/{project}/canvases/{}/run", canvas.id),
            &json!({ "expectedRevision": canvas.revision, "nodeIds": nodes }),
            "job",
        )
    }

    /// Reads characters out of a script and adds their nodes to the canvas.
    pub fn extract_characters(&self, project: &str, canvas: &str, text: &str) -> Result<Job> {
        let body = json!({ "text": text, "canvasId": canvas, "createCharacterNodes": true });
        self.post(
            &format!("/projects/{project}/extract-entities"),
            &body,
            "job",
        )
    }

    /// Joins the canvas's clips into one video.
    pub fn export_film(&self, project: &str, canvas: &str) -> Result<Job> {
        self.post(
            &format!("/projects/{project}/canvases/{canvas}/stitch"),
            &json!({}),
            "job",
        )
    }

    /// Renders the video editor's timeline into one film.
    pub fn export_timeline(
        &self,
        project: &str,
        canvas: &str,
        node: &str,
        timeline: &Timeline,
    ) -> Result<Job> {
        let body = json!({
            "nodeId": node, "timeline": timeline,
            "aspectRatio": timeline.aspect_ratio, "resolution": timeline.resolution,
            "fps": timeline.fps,
        });
        self.post(
            &format!("/projects/{project}/canvases/{canvas}/stitch"),
            &body,
            "job",
        )
    }

    /// Looks over an exported video for black or still stretches and loudness.
    pub fn check_film(&self, project: &str, path: &str) -> Result<FilmReport> {
        let route = format!("/projects/{project}/media/check");
        self.post(&route, &json!({ "path": path }), "report")
    }

    /// How long a video or audio file of the project runs.
    pub fn media_seconds(&self, project: &str, path: &str) -> Result<f64> {
        let query: String = path
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' | b'/' => {
                    char::from(b).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect();
        let route = format!("/projects/{project}/media/probe?path={query}");
        self.get(&route, "durationSec")
    }

    pub fn stories(&self) -> Result<Vec<Value>> {
        self.get("/interactive/stories", "stories")
    }

    pub fn story_templates(&self) -> Result<Vec<Value>> {
        self.get("/interactive/templates", "templates")
    }

    /// Every canvas with something on it, as (project, canvas, name).
    pub fn story_canvases(&self) -> Result<Vec<(String, String, String)>> {
        let mut found = Vec::new();
        for project in self.projects()?.iter().take(6) {
            for canvas in self.canvases(&project.id)? {
                let name = format!("{} · {}", project.name, canvas.label());
                found.push((project.id.clone(), canvas.id, name));
            }
        }
        Ok(found)
    }

    pub fn create_story(&self, project: &str, body: &Value) -> Result<Story> {
        self.post(&format!("/projects/{project}/interactive"), body, "story")
    }

    pub fn story_from_canvas(&self, project: &str, canvas: &str) -> Result<Story> {
        let body = json!({ "canvasId": canvas });
        let path = format!("/projects/{project}/interactive/import-canvas");
        self.post(&path, &body, "story")
    }

    pub fn story(&self, project: &str, id: &str) -> Result<Story> {
        self.get(&format!("/projects/{project}/interactive/{id}"), "story")
    }

    pub fn delete_story(&self, project: &str, id: &str) -> Result<()> {
        self.delete(&format!("/projects/{project}/interactive/{id}"))
    }

    fn story_path(story: &Story) -> String {
        format!("/projects/{}/interactive/{}", story.project_id, story.id)
    }

    pub fn save_story(&self, story: &Story) -> Result<Story> {
        let request = self.agent.put(self.url(&Self::story_path(story)));
        let response = request.header(TOKEN, &self.token).send_json(story);
        Self::read(response, "story")
    }

    pub fn validate_story(&self, story: &Story) -> Result<Value> {
        let path = format!("{}/validate", Self::story_path(story));
        self.post(&path, &json!({}), "validation")
    }

    pub fn generate_story_media(&self, story: &Story, body: &Value) -> Result<Story> {
        let path = format!("{}/generate-node", Self::story_path(story));
        // A video can take much longer than any other request.
        let request = self
            .agent
            .post(self.url(&path))
            .config()
            .timeout_global(Some(Duration::from_secs(1800)))
            .build();
        Self::read(request.header(TOKEN, &self.token).send_json(body), "story")
    }

    pub fn render_story_videos(&self, story: &Story) -> Result<Story> {
        let path = format!("{}/render-videos", Self::story_path(story));
        self.post(&path, &json!({}), "story")
    }

    /// The playable story as one `html` file or a `zip`.
    pub fn export_story(&self, story: &Story, format: &str) -> Result<Vec<u8>> {
        let path = format!("{}/export", Self::story_path(story));
        let body = json!({ "format": format, "allowPlaceholders": true });
        let request = self.agent.post(self.url(&path));
        let mut response = request.header(TOKEN, &self.token).send_json(&body)?;
        let status = response.status().as_u16();
        let bytes = response
            .body_mut()
            .with_config()
            .limit(1 << 30)
            .read_to_vec()?;
        if status >= 400 {
            let error: Value = serde_json::from_slice(&bytes).unwrap_or_default();
            let message = if error["code"] == "EXPORT_BLOCKED" {
                "Fix the problems that Check reports, then export again."
            } else {
                error["error"].as_str().unwrap_or("The export failed")
            };
            return Err(Status(status, message.to_owned()).into());
        }
        Ok(bytes)
    }

    pub fn adapt_sessions(&self) -> Result<Vec<Value>> {
        self.get("/remake/adapt/sessions", "sessions")
    }

    pub fn adapt_session(&self, id: &str) -> Result<Value> {
        self.get(&format!("/remake/adapt/{id}"), "")
    }

    /// Breaks down a story, a link, or the video file if one is given.
    pub fn adapt_analyze(&self, fields: &[(&str, String)], video: Option<&Path>) -> Result<Value> {
        let path = "/remake/adapt/analyze";
        let Some(video) = video else {
            let body: serde_json::Map<String, Value> = fields
                .iter()
                .map(|(name, value)| ((*name).to_owned(), json!(value)))
                .collect();
            return self.post(path, &Value::Object(body), "analysis");
        };
        self.post_file(path, fields, "video", video, "analysis")
    }

    /// Posts text fields and one file as a form.
    fn post_file<T: DeserializeOwned>(
        &self,
        path: &str,
        fields: &[(&str, String)],
        field: &str,
        file: &Path,
        key: &str,
    ) -> Result<T> {
        let boundary = crate::edits::new_id("rustyvision");
        let mut body = Vec::new();
        for (name, value) in fields {
            body.extend(format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .bytes());
        }
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .context("The file name is not valid text")?
            .replace(['"', '\r', '\n'], "_");
        body.extend(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\n\
                 Content-Type: application/octet-stream\r\n\r\n"
            )
            .bytes(),
        );
        body.extend(std::fs::read(file)?);
        body.extend(format!("\r\n--{boundary}--\r\n").bytes());
        let request = self.agent.post(self.url(path));
        let kind = format!("multipart/form-data; boundary={boundary}");
        let request = request
            .header(TOKEN, &self.token)
            .header("Content-Type", kind);
        Self::read(request.send(&body[..]), key)
    }

    /// What is said in an audio file, read by the first of the user's
    /// providers that offers a transcription model.
    pub fn transcribe(&self, audio: &Path) -> Result<String> {
        let providers = self.providers()?;
        let usable = providers
            .iter()
            .filter(|p| p.enabled && p.has_api_key && p.kind == "openai-compatible");
        for provider in usable {
            let path = format!("/file-transcription/models?providerId={}", provider.id);
            // A provider that cannot list such models is passed over.
            let Ok(mut target) = self.get::<Value>(&path, "") else {
                continue;
            };
            let Some(model) = target["models"].get(0).cloned() else {
                continue;
            };
            target["model"] = model["id"].clone();
            target["binding"] = model["binding"].clone();
            target["kind"] = json!("audio");
            target["count"] = json!(1);
            if let Some(object) = target.as_object_mut() {
                object.remove("models");
            }
            let fields = [("confirmation", target.to_string())];
            return self.post_file("/file-transcription", &fields, "file", audio, "text");
        }
        Err(anyhow!(
            "Add a provider with a transcription model, such as OpenAI or Groq Whisper, in Settings."
        ))
    }

    pub fn adapt_draft(&self, body: &Value) -> Result<Value> {
        self.post("/remake/adapt/draft-script", body, "draft")
    }

    pub fn adapt_build(&self, body: &Value) -> Result<Value> {
        self.post("/remake/adapt/build-workflow", body, "workflow")
    }

    /// The token the MCP endpoint takes, read from the server's own
    /// connection snippet.
    pub fn mcp_token(&self) -> Result<String> {
        let clients: Value = self.get("/mcp/config", "clients")?;
        clients[0]["httpConfigText"]
            .as_str()
            .and_then(|text| text.split_once("Bearer "))
            .and_then(|(_, rest)| rest.split('"').next())
            .map(str::to_owned)
            .context("The server offers no MCP token")
    }

    pub fn job(&self, project: &str, job: &str) -> Result<Job> {
        self.get(&format!("/jobs/{job}?projectId={project}"), "job")
    }

    pub fn cancel_job(&self, project: &str, job: &str) -> Result<()> {
        self.post::<Value>(
            &format!("/jobs/{job}/cancel?projectId={project}"),
            &json!({}),
            "",
        )
        .map(drop)
    }

    pub fn specs(&self, kind: &str, model: &Model, mode: &str, ratio: &str) -> Result<Specs> {
        let optional = |v: &str| (!v.is_empty()).then(|| v.to_owned());
        let request = self
            .agent
            .post(format!("{}/rustyvision/specs", self.base))
            .header(TOKEN, &self.token);
        let body = json!({
            "kind": kind, "model": model, "mode": optional(mode), "ratio": optional(ratio),
        });
        Self::read(request.send_json(&body), "")
    }

    // Assets

    pub fn assets(&self, project: &str) -> Result<Vec<Asset>> {
        self.get(&format!("/projects/{project}/assets"), "assets")
    }

    /// Every project's assets, newest first.
    pub fn all_assets(&self) -> Result<Vec<Asset>> {
        let mut list: Vec<Asset> = self.get("/assets", "assets")?;
        list.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(list)
    }

    pub fn upload_asset(&self, project: &str, file: &Path) -> Result<Asset> {
        self.upload(
            &format!("/projects/{project}/assets"),
            file,
            "application/octet-stream",
            "asset",
        )
    }

    // Providers, models and settings

    pub fn providers(&self) -> Result<Vec<Provider>> {
        let mut list: Vec<Provider> = self.get("/providers", "providers")?;
        list.retain(|p| p.kind != HIDDEN_PROVIDER_KIND);
        Ok(list)
    }

    /// An empty `api_key` keeps the stored key.
    pub fn save_provider(&self, id: &str, api_key: &str, base_url: &str) -> Result<()> {
        let mut body = json!({ "id": id, "enabled": true });
        if !api_key.is_empty() {
            body["apiKey"] = json!(api_key);
        }
        if !base_url.is_empty() {
            body["baseUrl"] = json!(base_url);
        }
        self.post::<Value>("/providers", &body, "provider")?;
        Ok(())
    }

    /// Adds an OpenAI-compatible service.
    pub fn add_provider(&self, id: &str, name: &str, base_url: &str) -> Result<()> {
        let body = json!({
            "id": id, "name": name, "baseUrl": base_url,
            "kind": "openai-compatible", "enabled": true, "createOnly": true,
        });
        self.post::<Value>("/providers", &body, "provider")?;
        Ok(())
    }

    /// Names a model of a custom provider and says what it makes, for models
    /// the server cannot classify by itself.
    pub fn declare_model(&self, provider: &str, model: &str, modality: &str) -> Result<()> {
        let protocol = match modality {
            "image" => "images",
            "video" => "openai-videos",
            "audio" => "openai-speech",
            _ => "chat-completions",
        };
        let current: Vec<Provider> = self.get("/providers", "providers")?;
        let mut rows = current
            .into_iter()
            .find(|p| p.id == provider)
            .context("No such provider")?
            .custom_models;
        rows.retain(|row| row["id"] != model);
        rows.push(json!({
            "id": model, "name": model, "displayName": model, "costTier": "standard",
            "providerId": provider, "providerKind": "openai-compatible",
            "modality": modality, "categories": [],
            "compatible": {
                "source": "manual", "protocol": protocol,
                "declared": { "modality": modality, "protocol": protocol },
            },
        }));
        let body = json!({ "id": provider, "customModels": rows });
        self.post::<Value>("/providers", &body, "provider")?;
        Ok(())
    }

    pub fn set_provider_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        let body = json!({ "id": id, "enabled": enabled });
        self.post::<Value>("/providers", &body, "provider")?;
        Ok(())
    }

    pub fn account(&self, provider: &str) -> Result<Account> {
        self.get(&format!("/providers/{provider}/account"), "account")
    }

    /// Returns the sign-in page to open in the browser.
    pub fn sign_in(&self, provider: &str) -> Result<String> {
        self.post(&format!("/providers/{provider}/sign-in"), &json!({}), "url")
    }

    pub fn sign_out(&self, provider: &str) -> Result<()> {
        self.post::<Value>(&format!("/providers/{provider}/sign-out"), &json!({}), "")?;
        Ok(())
    }

    pub fn set_show_all_models(&self, id: &str, on: bool) -> Result<()> {
        let body = json!({ "id": id, "showAllModels": on });
        self.post::<Value>("/providers", &body, "provider")?;
        Ok(())
    }

    pub fn delete_provider(&self, id: &str) -> Result<()> {
        self.delete(&format!("/providers/{id}"))
    }

    pub fn test_provider(&self, id: &str) -> Result<String> {
        let result: Value = self.post(&format!("/providers/{id}/test"), &json!({}), "")?;
        let message = result["message"]
            .as_str()
            .unwrap_or("No details")
            .to_owned();
        match result["ok"].as_bool() {
            Some(true) => Ok(message),
            _ => Err(anyhow!(message)),
        }
    }

    pub fn models(&self) -> Result<Vec<Model>> {
        let mut list: Vec<Model> = self.get("/models", "models")?;
        list.retain(|m| m.provider_kind != HIDDEN_PROVIDER_KIND && m.available != Some(false));
        Ok(list)
    }

    pub fn materials(&self) -> Result<Vec<Material>> {
        self.get("/materials", "materials")
    }

    pub fn settings(&self) -> Result<Value> {
        self.get("/settings", "settings")
    }

    pub fn save_settings(&self, patch: &Value) -> Result<Value> {
        self.patch("/settings", patch, "settings")
    }

    // Agent

    pub fn sessions(&self, project: &str, canvas: &str) -> Result<Vec<Session>> {
        self.get(
            &format!("/projects/{project}/agent/sessions?canvasId={canvas}"),
            "sessions",
        )
    }

    pub fn session(&self, project: &str, session: &str) -> Result<Session> {
        self.get(
            &format!("/projects/{project}/agent/sessions/{session}"),
            "session",
        )
    }

    /// Which engine and model a chat uses from its next turn.
    pub fn set_engine(&self, project: &str, session: &str, agent: &str, model: &str) -> Result<()> {
        self.patch::<Value>(
            &format!("/projects/{project}/agent/sessions/{session}"),
            &json!({ "agentId": agent, "modelId": model }),
            "",
        )
        .map(drop)
    }

    /// Whether Claude Code is installed and not known to be signed out.
    pub fn claude_code_ready(&self) -> Result<bool> {
        let agents: Vec<Value> = self.get("/agents", "agents")?;
        Ok(agents.iter().any(|agent| {
            agent["id"] == "claude" && agent["installed"] == true && agent["auth"] != "missing"
        }))
    }

    pub fn create_session(&self, project: &str, canvas: &str) -> Result<Session> {
        self.post(
            &format!("/projects/{project}/agent/sessions"),
            &json!({ "canvasId": canvas }),
            "session",
        )
    }

    /// Starts a turn and returns at once. Poll `session` for the reply.
    pub fn send_message(
        &self,
        project: &str,
        session: &str,
        canvas: &str,
        turn: &Turn,
    ) -> Result<()> {
        // Unless told to run freely, the agent asks first: a run can cost money.
        let permission = if turn.auto_run { "auto" } else { "on-request" };
        let mut body = json!({
            "content": turn.content, "canvasId": canvas, "selectedNodeIds": turn.selected,
            "permissionMode": permission, "attachments": turn.attachments,
        });
        if let Some(model) = &turn.model {
            body["modelId"] = json!(model);
        }
        if !turn.follow_up.is_empty() {
            body["followUpMode"] = json!(turn.follow_up);
        }
        if !turn.skills.is_empty() {
            body["skillIds"] = json!(turn.skills);
        }
        self.post::<Value>(
            &format!("/projects/{project}/agent/sessions/{session}/messages?wait=0"),
            &body,
            "",
        )
        .map(drop)
    }

    /// Drops a message that is waiting its turn, or sends it at once.
    pub fn queued(&self, project: &str, session: &str, id: &str, send: bool) -> Result<()> {
        let path = format!("/projects/{project}/agent/sessions/{session}/queue/{id}");
        if send {
            self.post::<Value>(&format!("{path}/send"), &json!({}), "")
                .map(drop)
        } else {
            self.delete(&path)
        }
    }

    // Skills

    pub fn skills(&self) -> Result<Vec<Skill>> {
        let mut skills: Vec<Skill> = self.get("/skills", "skills")?;
        skills.iter_mut().for_each(Skill::rebrand);
        Ok(skills)
    }

    pub fn set_skill(&self, id: &str, enabled: bool) -> Result<()> {
        self.patch::<Value>(&format!("/skills/{id}"), &json!({ "enabled": enabled }), "")
            .map(drop)
    }

    /// Copies a folder holding a `SKILL.md` into the user's skills.
    pub fn import_skill(&self, folder: &Path) -> Result<()> {
        let body = json!({ "sourceDir": folder });
        self.post::<Value>("/skills/import", &body, "skill")
            .map(drop)
    }

    pub fn answer_approval(
        &self,
        project: &str,
        session: &str,
        approval: &str,
        approve: bool,
    ) -> Result<()> {
        self.post::<Value>(
            &format!("/projects/{project}/agent/sessions/{session}/approve"),
            &json!({
                "approvalId": approval,
                "decision": if approve { "approve" } else { "deny" },
            }),
            "",
        )
        .map(drop)
    }

    pub fn stop_session(&self, project: &str, session: &str) -> Result<()> {
        self.post::<Value>(
            &format!("/projects/{project}/agent/sessions/{session}/stop"),
            &json!({}),
            "",
        )
        .map(drop)
    }
}

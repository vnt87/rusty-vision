//! The canvas screen: state, editing, saving and running. One screen shows one
//! canvas; switching canvases makes a new one, so late replies cannot mix them.

mod agent;
mod dock;
mod review;
mod view;

use rustyvision::i18n::{t, tf};
use rustyvision::prefs;
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::*;
use rustyvision::{
    api::Api,
    edits::{self, Edit, new_id, new_node},
    model::{
        Asset, Canvas, CanvasSummary, Edge, Job, Material, Model, Node, Object, Position, Project,
        Specs,
    },
    ports,
    stage::Stage,
    timeline::Timeline,
};

use super::storyboard::{self, Storyboard};
use serde_json::{Value, json};

pub const NODE_WIDTH: f32 = 320.;
pub const NODE_HEIGHT: f32 = 210.;
use super::director::{self, Director};
use super::editor::{self, Media, VideoEditor};

const SAVE_DELAY: Duration = Duration::from_millis(300);
const POLL: Duration = Duration::from_secs(1);
const UNDO_LIMIT: usize = 100;
/// The job key for a run of the whole canvas or a film export.
const WHOLE: &str = "";

pub enum Event {
    /// Back to the project list.
    Close,
    /// Show another canvas of this project.
    Switch(Box<Project>),
    Settings,
}

/// Which list of options is open.
#[derive(Clone, Copy, PartialEq)]
pub enum Menu {
    Add,
    Nodes,
    Library,
    Mention,
    Model,
    Mode,
    Spec,
    Voice,
    Help,
    Preset(&'static str),
}

enum Drag {
    Pan {
        start: Point<Pixels>,
        from: (f32, f32),
    },
    /// The pressed node, and every selected node moving with it.
    Nodes {
        start: Point<Pixels>,
        from: Vec<(String, Position)>,
    },
    /// A rectangle that selects what it touches.
    Box { start: Point<Pixels> },
}

pub struct CanvasScreen {
    api: Api,
    project: Project,
    canvas_id: String,
    canvases: Vec<CanvasSummary>,
    /// The last copy the server confirmed.
    server: Canvas,
    /// `server` with the unsaved edits applied. This is what is drawn.
    view: Canvas,
    pending: Vec<Edit>,
    undo: Vec<Canvas>,
    redo: Vec<Canvas>,
    /// Consecutive changes with the same tag undo as one step.
    last_action: String,
    saving: bool,
    save_timer: u64,
    loaded: bool,
    needs_fit: bool,
    pan: (f32, f32),
    zoom: f32,
    drag: Option<Drag>,
    /// Where the pointer is, for the line being drawn to a new connection.
    cursor: Point<Pixels>,
    /// The project's files, for the library panel.
    library: Vec<Asset>,
    selected: Option<String>,
    /// Nodes selected besides `selected`.
    also: HashSet<String>,
    connecting: Option<String>,
    menu: Option<Menu>,
    show_agent: bool,
    /// The open video editor and the node whose timeline it edits.
    editor: Option<(Entity<VideoEditor>, String, Subscription)>,
    /// The open storyboard and its script node.
    board: Option<(Entity<Storyboard>, Option<String>, Subscription)>,
    /// The open 3D director and the stage node it edits.
    director: Option<(Entity<Director>, String, Subscription)>,
    /// The batch run being looked over, and the one that was agreed to.
    review: Option<review::Review>,
    approved: Option<review::Review>,
    prompt: Entity<TextareaState>,
    agent: Entity<agent::Agent>,
    models: Vec<Model>,
    materials: Vec<Material>,
    defaults: Value,
    /// Model options by the model, mode and ratio they were asked for.
    specs: HashMap<String, Specs>,
    /// Running jobs by node id, or `WHOLE`.
    jobs: HashMap<String, Job>,
    run_after_save: Option<String>,
    status: SharedString,
    focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Event> for CanvasScreen {}

impl CanvasScreen {
    pub fn new(api: Api, project: Project, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prompt = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 6)
                .placeholder(t("Describe what to make"))
        });
        let canvas_id = project
            .active_canvas_id
            .clone()
            .or_else(|| project.canvases.first().map(|c| c.id.clone()))
            .unwrap_or_default();
        let agent =
            cx.new(|cx| agent::Agent::new(api.clone(), &project.id, &canvas_id, window, cx));
        let subscriptions = vec![
            cx.subscribe(&prompt, |this, input, event, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let value = input.read(cx).value().to_string();
                let Some(node) = this.selected_node() else {
                    return;
                };
                if node.text("prompt") != value {
                    let longer = value.len() > node.text("prompt").len();
                    // Typing "@" offers the things the prompt can point at.
                    let typed_at = value.ends_with('@') && longer;
                    let id = node.id.clone();
                    if typed_at {
                        this.menu = Some(Menu::Mention);
                        this.load_library(cx);
                    }
                    let tag = format!("prompt:{id}");
                    this.act(&tag, vec![Edit::Set(id, "prompt", json!(value))], cx);
                }
            }),
            // The agent edits the canvas on the server.
            cx.subscribe(&agent, |this, _, _: &agent::Changed, cx| this.refresh(cx)),
        ];
        let mut this = Self {
            api,
            project,
            canvas_id,
            canvases: Vec::new(),
            server: Canvas::default(),
            view: Canvas::default(),
            pending: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            last_action: String::new(),
            saving: false,
            save_timer: 0,
            loaded: false,
            needs_fit: false,
            pan: (40., 40.),
            zoom: 1.,
            drag: None,
            cursor: Point::default(),
            library: Vec::new(),
            selected: None,
            also: HashSet::new(),
            connecting: None,
            menu: None,
            show_agent: true,
            editor: None,
            board: None,
            director: None,
            review: None,
            approved: None,
            prompt,
            agent,
            models: Vec::new(),
            materials: Vec::new(),
            defaults: Value::Null,
            specs: HashMap::new(),
            jobs: HashMap::new(),
            run_after_save: None,
            status: t("Loading canvas…").into(),
            focus: cx.focus_handle(),
            bounds: Rc::default(),
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this.load_models(cx);
        this.load_library(cx);
        this
    }

    /// Puts a prompt in the agent panel. Without a skill it is sent at once.
    pub fn tell_agent(
        &mut self,
        prompt: &str,
        skill: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_agent = true;
        self.agent.update(cx, |agent, cx| {
            agent.prepare(prompt, skill, window, cx);
        });
        cx.notify();
    }

    pub fn project_id(&self) -> &str {
        &self.project.id
    }

    pub fn canvas_id(&self) -> &str {
        &self.canvas_id
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let (api, project, canvas) = (
            self.api.clone(),
            self.project.id.clone(),
            self.canvas_id.clone(),
        );
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_spawn(async move {
                    Ok::<_, anyhow::Error>((
                        api.canvas(&project, &canvas)?,
                        api.canvases(&project)?,
                    ))
                })
                .await;
            this.update(cx, |this, cx| {
                match loaded {
                    Ok((canvas, canvases)) => {
                        this.server = canvas.clone();
                        this.view = canvas;
                        this.canvases = canvases;
                        this.loaded = true;
                        this.needs_fit = true;
                        this.status = "".into();
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    /// Models, presets and defaults. Also called after Settings may have changed.
    pub fn load_models(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let listed = cx
                .background_spawn(async move {
                    Ok::<_, anyhow::Error>((api.models()?, api.materials()?, api.settings()?))
                })
                .await;
            this.update(cx, |this, cx| {
                match listed {
                    Ok((models, materials, settings)) => {
                        this.models = models;
                        this.materials = materials;
                        this.defaults = settings["defaultModels"].clone();
                        this.specs.clear();
                        this.load_specs(cx);
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn selected_node(&self) -> Option<&Node> {
        let id = self.selected.as_ref()?;
        self.view.nodes.iter().find(|n| &n.id == id)
    }

    fn model_of(&self, node: &Node) -> Option<&Model> {
        let (id, provider) = (node.text("model"), node.text("providerId"));
        self.models.iter().find(|m| {
            m.modality == ports::modality(&node.kind)
                && m.id == id
                && (provider.is_empty() || m.provider_id == provider)
        })
    }

    fn spec_key(node: &Node) -> String {
        format!(
            "{}|{}|{}|{}",
            node.text("providerId"),
            node.text("model"),
            node.text("mode"),
            node.text("aspectRatio")
        )
    }

    /// The options of the selected node's model, once they have arrived.
    fn selected_specs(&self) -> Specs {
        self.selected_node()
            .and_then(|node| self.specs.get(&Self::spec_key(node)))
            .cloned()
            .unwrap_or_default()
    }

    fn load_specs(&mut self, cx: &mut Context<Self>) {
        if let Some(node) = self.selected_node().cloned() {
            self.load_specs_for(&node, cx);
        }
    }

    fn load_specs_for(&mut self, node: &Node, cx: &mut Context<Self>) {
        let key = Self::spec_key(node);
        let Some(model) = self.model_of(node).cloned() else {
            return;
        };
        if self.specs.contains_key(&key) {
            return;
        }
        let (kind, mode, ratio) = (
            node.kind.clone(),
            node.text("mode").to_owned(),
            node.text("aspectRatio").to_owned(),
        );
        // Holds the place so the same options are not asked for twice.
        self.specs.insert(key.clone(), Specs::default());
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let asked = cx
                .background_spawn(async move { api.specs(&kind, &model, &mode, &ratio) })
                .await;
            this.update(cx, |this, cx| {
                match asked {
                    Ok(specs) => {
                        this.specs.insert(key, specs);
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    /// Makes one undoable change.
    fn act(&mut self, tag: &str, edits: Vec<Edit>, cx: &mut Context<Self>) {
        if !self.loaded || edits.is_empty() {
            return;
        }
        if tag.is_empty() || tag != self.last_action {
            self.remember(self.view.clone());
        }
        self.last_action = tag.to_owned();
        for edit in edits {
            self.apply(edit, cx);
        }
        self.load_specs(cx);
    }

    fn remember(&mut self, before: Canvas) {
        self.undo.push(before);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Undo when `back`, otherwise redo.
    fn travel(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some(wanted) = from.pop() else {
            return;
        };
        to.push(self.view.clone());
        self.last_action.clear();
        for edit in edits::restore(&self.view, &wanted) {
            self.apply(edit, cx);
        }
        let selected = self.selected_node().map(|n| n.id.clone());
        self.select(selected, window, cx);
    }

    fn apply(&mut self, edit: Edit, cx: &mut Context<Self>) {
        edit.apply(&mut self.view);
        self.pending.push(edit);
        self.save_timer += 1;
        let timer = self.save_timer;
        // A strong handle: the save must happen even if another screen opens.
        let this = cx.entity();
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            this.update(cx, |this, cx| {
                if this.save_timer == timer {
                    this.save(cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        if self.pending.is_empty() {
            if let Some(node) = self.run_after_save.take() {
                self.start_run(node, cx);
            }
            return;
        }
        self.saving = true;
        let edits = std::mem::take(&mut self.pending);
        let (api, project, base) = (
            self.api.clone(),
            self.project.id.clone(),
            self.server.clone(),
        );
        let this = cx.entity();
        cx.spawn(async move |_, cx| {
            let (saved, edits) = cx
                .background_spawn(async move {
                    let saved = api.save_edits(&project, &base, &edits);
                    (saved, edits)
                })
                .await;
            this.update(cx, |this, cx| {
                this.saving = false;
                match saved {
                    Ok(canvas) => {
                        this.replace(canvas);
                        this.save(cx);
                    }
                    Err(error) => {
                        // Keep the edits; the next change retries them.
                        let newer = std::mem::replace(&mut this.pending, edits);
                        this.pending.extend(newer);
                        this.run_after_save = None;
                        this.status = tf("Not saved: {}", &[&format!("{:#}", error)]).into();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Saves on this thread, for when the screen or the app is closing.
    pub fn save_now(&mut self) {
        if self.saving || self.pending.is_empty() {
            return;
        }
        let edits = std::mem::take(&mut self.pending);
        match self.api.save_edits(&self.project.id, &self.server, &edits) {
            Ok(canvas) => self.replace(canvas),
            Err(error) => eprintln!("Canvas not saved: {error:#}"),
        }
    }

    /// Takes a newer server copy and keeps the unsaved edits on top.
    fn replace(&mut self, canvas: Canvas) {
        self.server = canvas.clone();
        self.view = canvas;
        for edit in &self.pending {
            edit.apply(&mut self.view);
        }
    }

    /// Reads the canvas again, unless a save is about to do it.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let (api, project, canvas) = (
            self.api.clone(),
            self.project.id.clone(),
            self.canvas_id.clone(),
        );
        cx.spawn(async move |this, cx| {
            let read = cx
                .background_spawn(async move { api.canvas(&project, &canvas) })
                .await;
            this.update(cx, |this, cx| {
                match read {
                    Ok(canvas) if !this.saving && this.drag.is_none() => this.replace(canvas),
                    Ok(_) => {}
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn run(&mut self, node: String, cx: &mut Context<Self>) {
        self.status = "".into();
        self.menu = None;
        self.run_after_save = Some(node);
        self.save(cx);
    }

    fn start_run(&mut self, node: String, cx: &mut Context<Self>) {
        let mut canvas = self.server.clone();
        if node == WHOLE {
            let approved = self.approved.take().unwrap_or_default();
            // Only what was reviewed, with the choices made there.
            let nodes: Vec<String> = self
                .runnable()
                .into_iter()
                .filter(|id| approved.ids.contains(id))
                .collect();
            if nodes.is_empty() {
                return;
            }
            for ((id, key), value) in approved.choices {
                Edit::Set(id, key, value).apply(&mut canvas);
            }
            self.start_job(node, cx, move |api, project| {
                api.run_nodes(project, &canvas, &nodes)
            });
        } else {
            let id = node.clone();
            self.start_job(node, cx, move |api, project| {
                api.run_node(project, &canvas, &id)
            });
        }
    }

    /// Nodes that have a usable model picked.
    fn runnable(&self) -> Vec<String> {
        self.view
            .nodes
            .iter()
            .filter(|n| self.model_of(n).is_some())
            .map(|n| n.id.clone())
            .collect()
    }

    /// Opens the storyboard of a script node, or of the first one there is.
    fn open_board(&mut self, node: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded {
            return;
        }
        let node = node.or_else(|| {
            let found = self.view.nodes.iter().find(|n| is_script(&n.kind));
            found.map(|n| n.id.clone())
        });
        let (root, canvas, script) = (
            self.project.root_dir.clone(),
            self.view.clone(),
            node.clone(),
        );
        let board = cx.new(|cx| Storyboard::new(root, canvas, script, window, cx));
        let subscription = cx.subscribe_in(&board, window, |this, _, event, window, cx| {
            this.board_event(event, window, cx);
        });
        self.menu = None;
        self.board = Some((board, node, subscription));
        cx.notify();
    }

    fn board_event(
        &mut self,
        event: &storyboard::Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let script = self
            .board
            .as_ref()
            .and_then(|(_, node, _)| node.clone())
            .and_then(|id| self.view.nodes.iter().find(|n| n.id == id))
            .cloned();
        match event {
            // Not an undo step: a run writes the shots too.
            storyboard::Event::Shots(shots) => {
                if let Some(script) = script {
                    self.apply(Edit::Set(script.id, "scriptShots", json!(shots)), cx);
                }
            }
            storyboard::Event::CreateNodes => {
                let Some(script) = script else { return };
                let shots = script.data.get("scriptShots").and_then(Value::as_array);
                let (mut changes, linked) =
                    edits::shot_nodes(&script, shots.map_or(&[], Vec::as_slice));
                if changes.is_empty() {
                    self.status = t("Every shot already has its nodes.").into();
                    return cx.notify();
                }
                for change in &mut changes {
                    if let Edit::Add(node) = change {
                        self.prefer_model(node);
                    }
                }
                let count = changes.len() / 3;
                self.act("", changes, cx);
                self.apply(Edit::Set(script.id, "scriptShots", json!(linked)), cx);
                self.status = tf("Added pictures and clips for {} shots.", &[&count]).into();
            }
            storyboard::Event::Characters => {
                let Some(script) = script else { return };
                let shots = script.data.get("scriptShots").and_then(Value::as_array);
                let text = match script.text("prompt") {
                    "" => shots.map_or_else(String::new, |s| json!(s).to_string()),
                    prompt => prompt.to_owned(),
                };
                if text.is_empty() {
                    self.status = t("Write the story or add shots first.").into();
                    return cx.notify();
                }
                let canvas = self.canvas_id.clone();
                self.start_job(script.id, cx, move |api, project| {
                    api.extract_characters(project, &canvas, &text)
                });
            }
            storyboard::Event::Locate(id) => {
                self.board = None;
                self.center(id, window, cx);
            }
            storyboard::Event::Close => self.board = None,
        }
        cx.notify();
    }

    /// Brings a node to the middle of the view and selects it.
    fn center(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.view.nodes.iter().find(|n| n.id == id) else {
            return;
        };
        let at = node.position;
        let size = self.bounds.get().size;
        self.pan = (
            f32::from(size.width) / 2. - (at.x as f32 + NODE_WIDTH / 2.) * self.zoom,
            f32::from(size.height) / 3. - (at.y as f32 + NODE_HEIGHT / 2.) * self.zoom,
        );
        self.select(Some(id.to_owned()), window, cx);
    }

    /// Gives a new node the default model of its kind.
    fn prefer_model(&self, node: &mut Node) {
        let kind = ports::modality(&node.kind);
        let preferred = self.defaults[kind].as_str().unwrap_or("");
        let of_kind = || self.models.iter().filter(|m| m.modality == kind);
        if let Some(model) = of_kind()
            .find(|m| m.preferred)
            .or_else(|| of_kind().find(|m| m.id == preferred))
        {
            node.data.insert("model".into(), json!(model.id));
            node.data
                .insert("providerId".into(), json!(model.provider_id));
        }
    }

    /// Opens the video editor on an editor node, adding one if none exists.
    fn open_editor(&mut self, node: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded {
            return;
        }
        let node = node.or_else(|| {
            let found = self.view.nodes.iter().find(|n| n.kind == "editor");
            found.map(|n| n.id.clone())
        });
        let node = node.unwrap_or_else(|| {
            let right = self.view.nodes.iter().map(|n| n.position.x);
            let x = right.fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))));
            let position = Position {
                x: x.map_or(0., |x| x + f64::from(NODE_WIDTH) + 80.),
                y: 0.,
            };
            let added = new_node("editor", position);
            let id = added.id.clone();
            self.act("", vec![Edit::Add(added)], cx);
            id
        });
        let timeline = self
            .view
            .nodes
            .iter()
            .find(|n| n.id == node)
            .and_then(|n| n.data.get("editorTimeline"))
            .and_then(|saved| serde_json::from_value::<Timeline>(saved.clone()).ok())
            .unwrap_or_else(|| Timeline {
                aspect_ratio: match self.project.aspect_ratio.as_str() {
                    ratio @ ("9:16" | "1:1" | "4:3") => ratio.to_owned(),
                    _ => "16:9".to_owned(),
                },
                ..Timeline::default()
            });
        // What the canvas has made comes first, then the other project files.
        let mut media: Vec<Media> = Vec::new();
        for other in self.view.nodes.iter().filter(|n| n.id != node) {
            let Some(file) = other.output() else {
                continue;
            };
            let kind = match other.kind.as_str() {
                "image" | "video" | "audio" => other.kind.clone(),
                "editor" => "video".to_owned(),
                _ => continue,
            };
            media.push(Media {
                label: other.text("label").to_owned(),
                relative: file.to_owned(),
                kind,
            });
        }
        for asset in &self.library {
            let usable = matches!(asset.kind.as_str(), "image" | "video" | "audio");
            if usable && !media.iter().any(|m| m.relative == asset.relative_path) {
                media.push(Media {
                    label: asset.name.clone(),
                    relative: asset.relative_path.clone(),
                    kind: asset.kind.clone(),
                });
            }
        }
        let (api, project, root) = (
            self.api.clone(),
            self.project.id.clone(),
            self.project.root_dir.clone(),
        );
        let editor = cx.new(|cx| VideoEditor::new(api, project, root, timeline, media, window, cx));
        let subscription = cx.subscribe_in(&editor, window, |this, _, event, window, cx| {
            let Some((_, node, _)) = &this.editor else {
                return;
            };
            let node = node.clone();
            match event {
                editor::Event::Changed(timeline) => {
                    this.act(
                        "timeline",
                        vec![Edit::Set(node, "editorTimeline", json!(timeline))],
                        cx,
                    );
                }
                editor::Event::Export(timeline) => {
                    this.export_timeline(node, timeline.clone(), cx);
                }
                editor::Event::Check => {
                    let film = this
                        .view
                        .nodes
                        .iter()
                        .find(|n| n.id == node)
                        .and_then(|n| n.output());
                    if let Some((editor, _, _)) = &this.editor {
                        editor.update(cx, |editor, cx| editor.check_film(film, cx));
                    }
                }
                editor::Event::Close => {
                    this.editor = None;
                    window.focus(&this.focus, cx);
                    cx.notify();
                }
            }
        });
        self.editor = Some((editor, node, subscription));
        self.menu = None;
        cx.notify();
    }

    /// The wanted node of a kind, else the first, else a new one on the right.
    fn tool_node(&mut self, kind: &str, wanted: Option<String>, cx: &mut Context<Self>) -> String {
        if let Some(id) = wanted {
            return id;
        }
        if let Some(found) = self.view.nodes.iter().find(|n| n.kind == kind) {
            return found.id.clone();
        }
        let added = new_node(kind, self.beside(None));
        let id = added.id.clone();
        self.act("", vec![Edit::Add(added)], cx);
        id
    }

    /// A free spot to the right of `node`, or of everything.
    fn beside(&self, node: Option<&str>) -> Position {
        let near = node.and_then(|id| self.view.nodes.iter().find(|n| n.id == id));
        let right = self.view.nodes.iter().map(|n| n.position.x);
        let x = right.fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))));
        Position {
            x: x.map_or(0., |x| x + f64::from(NODE_WIDTH) + 80.),
            y: near.map_or(0., |n| n.position.y),
        }
    }

    fn open_director(&mut self, node: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded {
            return;
        }
        let node = self.tool_node("stage3d", node, cx);
        let stage = self
            .view
            .nodes
            .iter()
            .find(|n| n.id == node)
            .and_then(|n| n.data.get("stage3d"))
            .and_then(|saved| serde_json::from_value::<Stage>(saved.clone()).ok())
            .filter(|stage| !stage.cameras.is_empty())
            .unwrap_or_default();
        let director = cx.new(|cx| Director::new(stage, window, cx));
        let subscription = cx.subscribe_in(&director, window, |this, _, event, window, cx| {
            let Some((_, node, _)) = &this.director else {
                return;
            };
            let node = node.clone();
            match event {
                director::Event::Changed(stage) => {
                    this.act("stage", vec![Edit::Set(node, "stage3d", json!(stage))], cx);
                }
                director::Event::Captured(file, label) => {
                    this.add_file(file.clone(), label.clone(), &node, cx);
                }
                director::Event::Close => {
                    this.director = None;
                    window.focus(&this.focus, cx);
                    cx.notify();
                }
            }
        });
        self.director = Some((director, node, subscription));
        self.menu = None;
        cx.notify();
    }

    /// Uploads a file this app made and puts it on the canvas as a node.
    fn add_file(
        &mut self,
        file: std::path::PathBuf,
        label: String,
        near: &str,
        cx: &mut Context<Self>,
    ) {
        let (api, project, near) = (self.api.clone(), self.project.id.clone(), near.to_owned());
        cx.spawn(async move |this, cx| {
            let source = file.clone();
            let uploaded = cx
                .background_spawn(async move {
                    let asset = api.upload_asset(&project, &source);
                    // The project has its own copy now.
                    if let Err(error) = std::fs::remove_file(&source) {
                        eprintln!("Temporary file left behind: {error}");
                    }
                    asset
                })
                .await;
            this.update(cx, |this, cx| {
                match uploaded {
                    Ok(asset) => {
                        let mut node = new_node(&asset.kind, this.beside(Some(&near)));
                        node.data.insert("label".into(), json!(label));
                        node.data.insert("outputAssets".into(), json!([asset]));
                        this.act("", vec![Edit::Add(node)], cx);
                        this.load_library(cx);
                    }
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn export_timeline(&mut self, node: String, timeline: Timeline, cx: &mut Context<Self>) {
        self.save_now();
        let canvas = self.canvas_id.clone();
        self.status = t("Exporting the video…").into();
        self.start_job(WHOLE.to_owned(), cx, move |api, project| {
            api.export_timeline(project, &canvas, &node, &timeline)
        });
    }

    fn export_film(&mut self, cx: &mut Context<Self>) {
        self.save_now();
        let canvas = self.canvas_id.clone();
        self.status = t("Exporting the film…").into();
        self.start_job(WHOLE.to_owned(), cx, move |api, project| {
            api.export_film(project, &canvas)
        });
    }

    /// Starts a server job and follows it, redrawing the canvas as it goes.
    fn start_job(
        &mut self,
        key: String,
        cx: &mut Context<Self>,
        start: impl FnOnce(&Api, &str) -> anyhow::Result<Job> + Send + 'static,
    ) {
        if self.jobs.contains_key(&key) {
            return;
        }
        let (api, project, canvas_id) = (
            self.api.clone(),
            self.project.id.clone(),
            self.canvas_id.clone(),
        );
        self.jobs.insert(
            key.clone(),
            Job {
                id: String::new(),
                status: "queued".into(),
                progress: 0.,
                error: None,
            },
        );
        let this = cx.entity();
        cx.spawn(async move |_, cx| {
            let (start_api, start_project) = (api.clone(), project.clone());
            let started = cx
                .background_spawn(async move { start(&start_api, &start_project) })
                .await;
            let mut job = match started {
                Ok(job) => job,
                Err(error) => {
                    this.update(cx, |this, cx| {
                        this.jobs.remove(&key);
                        this.status = format!("{error:#}").into();
                        cx.notify();
                    });
                    return;
                }
            };
            loop {
                cx.background_executor().timer(POLL).await;
                let (api, project, id, canvas_id) = (
                    api.clone(),
                    project.clone(),
                    job.id.clone(),
                    canvas_id.clone(),
                );
                // Job first: once it has finished, the canvas read after it is final.
                let polled = cx
                    .background_spawn(async move {
                        anyhow::Ok((api.job(&project, &id)?, api.canvas(&project, &canvas_id)?))
                    })
                    .await;
                let done = this.update(cx, |this, cx| {
                    cx.notify();
                    match polled {
                        Ok((latest, canvas)) => {
                            job = latest;
                            if !this.saving && this.drag.is_none() {
                                this.replace(canvas);
                            }
                            if job.finished() {
                                this.jobs.remove(&key);
                                this.status = match &job.error {
                                    Some(error) => error.clone().into(),
                                    None if key == WHOLE => {
                                        t("Done. New files are under Assets.").into()
                                    }
                                    None => "".into(),
                                };
                            } else {
                                this.jobs.insert(key.clone(), job.clone());
                            }
                            job.finished()
                        }
                        Err(error) => {
                            this.jobs.remove(&key);
                            this.status =
                                tf("Lost track of the job: {}", &[&format!("{:#}", error)]).into();
                            true
                        }
                    }
                });
                if done {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn cancel(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(job) = self.jobs.get(key) else {
            return;
        };
        let (api, project, id) = (self.api.clone(), self.project.id.clone(), job.id.clone());
        cx.spawn(async move |this, cx| {
            let cancelled = cx
                .background_spawn(async move { api.cancel_job(&project, &id) })
                .await;
            this.update(cx, |this, cx| {
                if let Err(error) = cancelled {
                    this.status = format!("{error:#}").into();
                    cx.notify();
                }
            })
        })
        .detach();
    }

    fn select(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected != id {
            self.menu = None;
            self.last_action.clear();
        }
        self.selected = id;
        self.also.clear();
        let text = self
            .selected_node()
            .map(|n| n.text("prompt").to_owned())
            .unwrap_or_default();
        if self.prompt.read(cx).value() != text.as_str() {
            self.prompt
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        let selection = self
            .selected_node()
            .map(|n| (n.id.clone(), n.text("label").to_owned()));
        self.agent
            .update(cx, |agent, cx| agent.set_selection(selection, cx));
        self.load_specs(cx);
        cx.notify();
    }

    fn add(&mut self, kind: &str, window: &mut Window, cx: &mut Context<Self>) {
        let size = self.bounds.get().size;
        // Near the middle of the view, stepped so new nodes do not stack exactly.
        let step = (self.view.nodes.len() % 8) as f32 * 24.;
        let position = Position {
            x: f64::from(
                (f32::from(size.width) / 2. - self.pan.0) / self.zoom - NODE_WIDTH / 2. + step,
            ),
            y: f64::from(
                (f32::from(size.height) / 2. - self.pan.1) / self.zoom - NODE_HEIGHT / 2. + step,
            ),
        };
        let mut node = new_node(kind, position);
        self.prefer_model(&mut node);
        let id = node.id.clone();
        self.menu = None;
        self.act("", vec![Edit::Add(node)], cx);
        self.select(Some(id), window, cx);
    }

    fn is_selected(&self, id: &str) -> bool {
        self.selected.as_deref() == Some(id) || self.also.contains(id)
    }

    fn selection(&self) -> Vec<Node> {
        let nodes = self.view.nodes.iter();
        nodes.filter(|n| self.is_selected(&n.id)).cloned().collect()
    }

    /// Selects exactly these nodes.
    fn select_all_of(&mut self, ids: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let mut ids = ids.into_iter();
        self.select(ids.next(), window, cx);
        self.also = ids.collect();
        cx.notify();
    }

    /// Adds a node to the selection, or takes it out.
    fn toggle_selected(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let mut ids: Vec<_> = self.selection().into_iter().map(|n| n.id).collect();
        match ids.iter().position(|other| other == id) {
            Some(index) => {
                ids.remove(index);
            }
            None => ids.push(id.to_owned()),
        }
        self.select_all_of(ids, window, cx);
    }

    fn run_selected(&mut self, cx: &mut Context<Self>) {
        let ids = self.selection().into_iter().map(|n| n.id).collect();
        self.open_review(ids, cx);
    }

    fn remove_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changes: Vec<_> = self
            .selection()
            .into_iter()
            .map(|n| Edit::Remove(n.id))
            .collect();
        if !changes.is_empty() {
            self.act("", changes, cx);
            self.select(None, window, cx);
        }
    }

    fn duplicate_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changes = edits::duplicate_all(&self.view, &self.selection());
        let copies: Vec<_> = changes
            .iter()
            .filter_map(|change| match change {
                Edit::Add(node) => Some(node.id.clone()),
                _ => None,
            })
            .collect();
        if !copies.is_empty() {
            self.act("", changes, cx);
            self.select_all_of(copies, window, cx);
        }
    }

    fn connect(&mut self, source: &str, target: &str, cx: &mut Context<Self>) {
        let kind = |id: &str| {
            self.view
                .nodes
                .iter()
                .find(|n| n.id == id)
                .map(|n| &*n.kind)
        };
        let (Some(from), Some(to)) = (kind(source), kind(target)) else {
            return;
        };
        if source == target {
            return;
        }
        let Some((source_handle, mut target_handle)) = ports::connect(from, to) else {
            self.status = tf("A {} node cannot feed a {} node.", &[&from, &to]).into();
            return;
        };
        // A video's mode decides what an incoming picture is.
        let mode = self
            .view
            .nodes
            .iter()
            .find(|n| n.id == target)
            .map_or("", |n| n.text("mode"));
        if from == "image" && to == "video" {
            let taken = |handle: &str| {
                self.view
                    .edges
                    .iter()
                    .any(|e| e.target == target && e.target_handle.as_deref() == Some(handle))
            };
            target_handle = match mode {
                "first-last-frame" if taken("first_frame") => "last_frame",
                "reference-to-video" => "ref_image",
                _ => target_handle,
            };
        }
        let replaced = ports::single_slot(target_handle)
            .then(|| {
                self.view.edges.iter().find(|e| {
                    e.target == target && e.target_handle.as_deref() == Some(target_handle)
                })
            })
            .flatten()
            .map(|e| e.id.clone());
        self.status = "".into();
        let mut changes: Vec<Edit> = replaced.map(Edit::Disconnect).into_iter().collect();
        changes.push(Edit::Connect(Edge {
            id: new_id("edge"),
            source: source.to_owned(),
            target: target.to_owned(),
            source_handle: Some(source_handle),
            target_handle: Some(target_handle.to_owned()),
            rest: Object::new(),
        }));
        self.act("", changes, cx);
    }

    /// Names another node in the selected node's prompt, and links the two
    /// when the node can take that input.
    fn mention_node(&mut self, source: &str, cx: &mut Context<Self>) {
        let (Some(node), Some(other)) = (
            self.selected_node(),
            self.view.nodes.iter().find(|n| n.id == source),
        ) else {
            return;
        };
        let (id, kind) = (node.id.clone(), node.kind.clone());
        let prompt = edits::mention(node.text("prompt"), other.text("label"));
        let links = ports::connect(&other.kind, &kind).is_some()
            && !self
                .view
                .edges
                .iter()
                .any(|e| e.source == source && e.target == id);
        self.menu = None;
        if links {
            self.connect(source, &id, cx);
        }
        self.act("", vec![Edit::Set(id, "prompt", json!(prompt))], cx);
    }

    /// Names a library file in the prompt and attaches it as a reference.
    fn mention_asset(&mut self, index: usize, cx: &mut Context<Self>) {
        let (Some(node), Some(asset)) = (self.selected_node(), self.library.get(index)) else {
            return;
        };
        let id = node.id.clone();
        let prompt = edits::mention(node.text("prompt"), &asset.name);
        let mut changes = vec![Edit::Set(id.clone(), "prompt", json!(prompt))];
        if asset.kind != "text" && !node.inputs().contains(&asset.relative_path) {
            let mut all = node
                .data
                .get("inputAssets")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            all.extend(serde_json::to_value(asset).ok());
            changes.push(Edit::Set(id, "inputAssets", json!(all)));
        }
        self.menu = None;
        self.act("", changes, cx);
    }

    /// Imports files and attaches them to a node as references.
    fn upload_reference(&mut self, node: String, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach".into()),
        });
        let (api, project) = (self.api.clone(), self.project.id.clone());
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let uploaded = cx
                .background_spawn(async move {
                    paths
                        .iter()
                        .map(|path| {
                            let asset = api.upload_asset(&project, path)?;
                            Ok(serde_json::to_value(asset)?)
                        })
                        .collect::<anyhow::Result<Vec<Value>>>()
                })
                .await;
            this.update(cx, |this, cx| match uploaded {
                Ok(added) => {
                    let Some(current) = this.view.nodes.iter().find(|n| n.id == node) else {
                        return;
                    };
                    let mut all = current
                        .data
                        .get("inputAssets")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    all.extend(added);
                    this.act("", vec![Edit::Set(node, "inputAssets", json!(all))], cx);
                }
                Err(error) => {
                    this.status = tf("Upload failed: {}", &[&format!("{:#}", error)]).into();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Shows an earlier or later result of a node.
    fn show_take(&mut self, node: &str, step: i32, cx: &mut Context<Self>) {
        let Some(current) = self.view.nodes.iter().find(|n| n.id == node) else {
            return;
        };
        let Some(history) = current.data.get("takeHistory").and_then(Value::as_array) else {
            return;
        };
        let last = history.len().saturating_sub(1) as i32;
        let now = current.number("activeTakeIndex").map_or(last, |i| i as i32);
        let next = (now + step).clamp(0, last) as usize;
        let outputs = history[next]["outputAssets"].clone();
        let id = node.to_owned();
        self.apply(Edit::Set(id.clone(), "activeTakeIndex", json!(next)), cx);
        if outputs.is_array() {
            self.apply(Edit::Set(id, "outputAssets", outputs), cx);
        }
    }

    /// Adds or removes a style preset on a node.
    fn toggle_preset(&mut self, category: &str, preset: &str, cx: &mut Context<Self>) {
        let Some(node) = self.selected_node() else {
            return;
        };
        let mut ids = node.preset_ids(category);
        match ids.iter().position(|id| id == preset) {
            Some(index) => {
                ids.remove(index);
            }
            None => ids.push(preset.to_owned()),
        }
        let mut presets = node
            .data
            .get("presets")
            .cloned()
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        presets[format!("{category}Ids")] = json!(ids);
        let id = node.id.clone();
        self.act("", vec![Edit::Set(id, "presets", presets)], cx);
    }

    /// Moves the view so every node is on screen.
    fn fit(&mut self) {
        let size = self.bounds.get().size;
        let (width, height) = (f32::from(size.width), f32::from(size.height));
        let mut low = (f32::MAX, f32::MAX);
        let mut high = (f32::MIN, f32::MIN);
        for node in &self.view.nodes {
            let (x, y) = (node.position.x as f32, node.position.y as f32);
            low = (low.0.min(x), low.1.min(y));
            high = (high.0.max(x + NODE_WIDTH), high.1.max(y + NODE_HEIGHT));
        }
        if low.0 > high.0 || width <= 0. {
            self.pan = (80., 80.);
            self.zoom = 1.;
            return;
        }
        let (span_x, span_y) = (high.0 - low.0, high.1 - low.1);
        self.zoom = ((width - 120.) / span_x)
            .min((height - 160.) / span_y)
            .clamp(0.25, 1.);
        self.pan = (
            (width - span_x * self.zoom) / 2. - low.0 * self.zoom,
            (height - span_y * self.zoom) / 2. - low.1 * self.zoom,
        );
    }

    /// Zooms around a point given relative to the canvas.
    fn zoom_at(&mut self, factor: f32, at: (f32, f32), cx: &mut Context<Self>) {
        let zoom = (self.zoom * factor).clamp(0.25, 2.);
        let ratio = zoom / self.zoom;
        self.pan = (
            at.0 - (at.0 - self.pan.0) * ratio,
            at.1 - (at.1 - self.pan.1) * ratio,
        );
        self.zoom = zoom;
        cx.notify();
    }

    /// Sets up an empty node for one way of making it.
    fn quick_start(
        &mut self,
        node: &str,
        mode: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select(Some(node.to_owned()), window, cx);
        self.act(
            "",
            vec![Edit::Set(node.to_owned(), "mode", json!(mode))],
            cx,
        );
        self.status = match mode {
            "first-last-frame" => "Connect or upload a first frame, then a last frame.",
            _ => "Connect an image node, or upload a reference.",
        }
        .into();
    }

    fn export_project(&mut self, cx: &mut Context<Self>) {
        self.save_now();
        let folder = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from);
        let folder = folder.unwrap_or_default().join("Downloads");
        let name: String = self
            .project
            .name
            .chars()
            .map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c })
            .collect();
        let picked = cx.prompt_for_new_path(&folder, Some(&format!("{name}.zip")));
        let (api, id) = (self.api.clone(), self.project.id.clone());
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(target))) = picked.await else {
                return;
            };
            let done = cx
                .background_spawn(async move { api.export_project(&id, &target) })
                .await;
            this.update(cx, |this, cx| {
                this.status = match done {
                    Ok(()) => t("Project exported.").into(),
                    Err(error) => tf("Export failed: {}", &[&format!("{error:#}")]).into(),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn zoom_center(&mut self, factor: f32, cx: &mut Context<Self>) {
        let size = self.bounds.get().size;
        let at = (f32::from(size.width) / 2., f32::from(size.height) / 2.);
        self.zoom_at(factor, at, cx);
    }

    /// Creates, copies or deletes a canvas, then shows the one that results.
    fn change_canvas(&mut self, change: CanvasChange, cx: &mut Context<Self>) {
        self.save_now();
        let (api, mut project, current) = (
            self.api.clone(),
            self.project.clone(),
            self.canvas_id.clone(),
        );
        let count = self.canvases.len();
        cx.spawn(async move |this, cx| {
            let changed = cx
                .background_spawn(async move {
                    let next = match change {
                        CanvasChange::New => {
                            let name = format!("Canvas {}", count + 1);
                            api.create_canvas(&project.id, &name, None)?.id
                        }
                        CanvasChange::Duplicate => {
                            let name = format!("Canvas {}", count + 1);
                            api.create_canvas(&project.id, &name, Some(&current))?.id
                        }
                        CanvasChange::Delete => {
                            api.delete_canvas(&project.id, &current)?;
                            api.canvases(&project.id)?
                                .first()
                                .map(|c| c.id.clone())
                                .ok_or_else(|| anyhow::anyhow!(t("No canvas is left")))?
                        }
                    };
                    project.active_canvas_id = Some(next);
                    Ok::<_, anyhow::Error>(project)
                })
                .await;
            this.update(cx, |this, cx| match changed {
                Ok(project) => cx.emit(Event::Switch(Box::new(project))),
                Err(error) => {
                    this.status = format!("{error:#}").into();
                    cx.notify();
                }
            })
        })
        .detach();
    }

    fn open_canvas(&mut self, id: String, cx: &mut Context<Self>) {
        if id != self.canvas_id {
            let mut project = self.project.clone();
            project.active_canvas_id = Some(id);
            cx.emit(Event::Switch(Box::new(project)));
        }
    }

    fn load_library(&mut self, cx: &mut Context<Self>) {
        let (api, project) = (self.api.clone(), self.project.id.clone());
        cx.spawn(async move |this, cx| {
            let listed = cx
                .background_spawn(async move { api.assets(&project) })
                .await;
            this.update(cx, |this, cx| {
                match listed {
                    Ok(assets) => this.library = assets,
                    Err(error) => this.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
    }

    /// Attaches a library file to the selected node, or puts it on a new node.
    fn use_asset(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asset) = self.library.get(index) else {
            return;
        };
        let (kind, Ok(value)) = (asset.kind.clone(), serde_json::to_value(asset)) else {
            return;
        };
        self.menu = None;
        if let Some(node) = self.selected_node() {
            let mut all = node
                .data
                .get("inputAssets")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            all.push(value);
            let edit = Edit::Set(node.id.clone(), "inputAssets", json!(all));
            self.act("", vec![edit], cx);
        } else if ports::KINDS.contains(&kind.as_str()) {
            self.add(&kind, window, cx);
            if let Some(id) = self.selected.clone() {
                let edit = Edit::Set(id, "outputAssets", json!([value]));
                self.apply(edit, cx);
            }
        }
    }

    /// Finishes a connection on `target`, if one is being drawn.
    fn finish_connection(&mut self, target: &str, cx: &mut Context<Self>) {
        if self.connecting.as_deref().is_some_and(|s| s != target)
            && let Some(source) = self.connecting.take()
        {
            self.connect(&source, target, cx);
            cx.notify();
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor = event.position;
        if self.connecting.is_some() || matches!(self.drag, Some(Drag::Box { .. })) {
            cx.notify();
        }
        match &self.drag {
            Some(Drag::Pan { start, from }) => {
                let delta = event.position - *start;
                self.pan = (from.0 + f32::from(delta.x), from.1 + f32::from(delta.y));
            }
            Some(Drag::Nodes { start, from }) => {
                let delta = event.position - *start;
                for (id, from) in from {
                    if let Some(node) = self.view.nodes.iter_mut().find(|n| &n.id == id) {
                        node.position = Position {
                            x: from.x + f64::from(f32::from(delta.x) / self.zoom),
                            y: from.y + f64::from(f32::from(delta.y) / self.zoom),
                        };
                    }
                }
            }
            Some(Drag::Box { .. }) => {}
            None => return,
        }
        cx.notify();
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        match self.drag.take() {
            // A move is saved once, when the drag ends.
            Some(Drag::Nodes { from, .. }) => {
                let mut before = self.view.clone();
                let moved: Vec<_> = from
                    .into_iter()
                    .filter_map(|(id, from)| {
                        let node = self.view.nodes.iter().find(|n| n.id == id)?;
                        let to = node.position;
                        Edit::Move(id.clone(), from).apply(&mut before);
                        (to != from).then_some(Edit::Move(id, to))
                    })
                    .collect();
                if !moved.is_empty() {
                    self.remember(before);
                    self.last_action.clear();
                    for change in moved {
                        self.apply(change, cx);
                    }
                }
            }
            Some(Drag::Box { start }) => {
                let origin = self.bounds.get().origin;
                let at = |p: Point<Pixels>| {
                    (
                        f64::from((f32::from(p.x - origin.x) - self.pan.0) / self.zoom),
                        f64::from((f32::from(p.y - origin.y) - self.pan.1) / self.zoom),
                    )
                };
                let touched = edits::touching(
                    &self.view,
                    at(start),
                    at(event.position),
                    (f64::from(NODE_WIDTH), f64::from(NODE_HEIGHT)),
                );
                self.select_all_of(touched, window, cx);
            }
            Some(Drag::Pan { .. }) | None => {}
        }
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let moved = event.delta.pixel_delta(px(20.));
        // A trackpad moves the view, and zooms with Ctrl held.
        if prefs::get("wheel", "zoom") == "pan" && !event.modifiers.control {
            self.pan.0 += f32::from(moved.x);
            self.pan.1 += f32::from(moved.y);
            return cx.notify();
        }
        let delta = f32::from(moved.y);
        if delta == 0. {
            return;
        }
        // Keep the point under the cursor where it is.
        let cursor = event.position - self.bounds.get().origin;
        let factor = if delta > 0. { 1.1 } else { 1. / 1.1 };
        self.zoom_at(factor, (f32::from(cursor.x), f32::from(cursor.y)), cx);
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Typing in a text field must not edit the canvas.
        if !self.focus.is_focused(window) {
            return;
        }
        let key = event.keystroke.key.as_str();
        match (event.keystroke.modifiers.control, key) {
            (true, "z") => self.travel(!event.keystroke.modifiers.shift, window, cx),
            (true, "y") => self.travel(false, window, cx),
            (true, "d") => self.duplicate_selected(window, cx),
            (true, "a") => {
                let all = self.view.nodes.iter().map(|n| n.id.clone()).collect();
                self.select_all_of(all, window, cx);
            }
            (false, "delete" | "backspace") => self.remove_selected(window, cx),
            (false, "escape") => {
                self.connecting = None;
                self.menu = None;
                self.select(None, window, cx);
            }
            _ => {}
        }
    }
}

/// Whether a node of this kind holds a list of shots.
fn is_script(kind: &str) -> bool {
    matches!(kind, "script" | "director")
}

#[derive(Clone, Copy)]
pub enum CanvasChange {
    New,
    Duplicate,
    Delete,
}

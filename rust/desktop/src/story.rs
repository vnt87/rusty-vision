//! Interactive film: the original's story document, and the rules for playing
//! it (ported from `shared/interactive-engine.ts`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub type Variables = BTreeMap<String, Value>;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Variable {
    pub id: String,
    pub name: String,
    /// `number` or `boolean`.
    pub r#type: String,
    pub initial_value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Clause {
    pub variable_id: String,
    pub op: String,
    pub value: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Condition {
    pub mode: String,
    pub clauses: Vec<Clause>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub variable_id: String,
    pub op: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Choice {
    pub id: String,
    pub label: String,
    pub target_node_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<Condition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked_hint: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feedback_text: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Media {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poster_path: Option<String>,
    pub duration_ms: f64,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Media {
    /// The still to show: the poster, or the picture itself.
    pub fn picture(&self) -> Option<&str> {
        self.poster_path
            .as_deref()
            .or_else(|| self.asset_path.as_deref().filter(|p| !is_video(p)))
            .filter(|p| !p.starts_with("data:"))
    }

    pub fn file(&self) -> Option<&str> {
        self.asset_path
            .as_deref()
            .filter(|p| !p.starts_with("data:"))
    }
}

pub fn is_video(path: &str) -> bool {
    [".mp4", ".webm", ".mov"]
        .iter()
        .any(|end| path.to_ascii_lowercase().ends_with(end))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Ending {
    pub id: String,
    pub title: String,
    pub kind: String,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Node {
    pub id: String,
    pub code: String,
    pub title: String,
    /// `main`, `branch`, `converge` or `ending`.
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visual_prompt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dialogue: Option<String>,
    pub position: Point,
    pub media: Media,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_node_id: Option<String>,
    pub choices: Vec<Choice>,
    pub events: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ending: Option<Ending>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Story {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub aspect_ratio: String,
    pub start_node_id: String,
    pub variables: Vec<Variable>,
    pub nodes: Vec<Node>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Story {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    /// Every link leaving a node: the choices, then the straight continuation.
    pub fn targets<'a>(&self, node: &'a Node) -> Vec<&'a str> {
        if node.role == "ending" {
            return Vec::new();
        }
        let choices = node
            .choices
            .iter()
            .filter_map(|c| c.target_node_id.as_deref());
        choices.chain(node.next_node_id.as_deref()).collect()
    }

    /// Adds an empty scene to the right of the others and returns its id.
    pub fn add_node(&mut self) -> String {
        let number = self.nodes.len() + 1;
        let id = crate::edits::new_id("scene");
        let right = self.nodes.iter().map(|n| n.position.x).fold(0., f64::max);
        self.nodes.push(Node {
            id: id.clone(),
            code: format!("{number:02}"),
            title: format!("Scene {number}"),
            role: "main".to_owned(),
            position: Point {
                x: right + 260.,
                y: 64.,
            },
            media: Media {
                kind: "placeholder".to_owned(),
                duration_ms: 8000.,
                ..Media::default()
            },
            ..Node::default()
        });
        id
    }

    /// Removes a scene and every link that led to it.
    pub fn remove_node(&mut self, id: &str) {
        if id == self.start_node_id {
            return;
        }
        self.nodes.retain(|n| n.id != id);
        for node in &mut self.nodes {
            if node.next_node_id.as_deref() == Some(id) {
                node.next_node_id = None;
            }
            for choice in &mut node.choices {
                if choice.target_node_id.as_deref() == Some(id) {
                    choice.target_node_id = None;
                }
            }
        }
    }
}

/// The entry of `list` after `current`, going round.
fn after<'a>(list: &[&'a str], current: &str) -> &'a str {
    let at = list.iter().position(|item| *item == current);
    list[at.map_or(0, |i| (i + 1) % list.len())]
}

/// Editing variables and the rules of choices.
impl Story {
    fn is_flag(&self, id: &str) -> bool {
        self.variables
            .iter()
            .any(|v| v.id == id && v.r#type == "boolean")
    }

    fn next_variable(&self, current: &str) -> Option<String> {
        let ids: Vec<&str> = self.variables.iter().map(|v| v.id.as_str()).collect();
        (!ids.is_empty()).then(|| after(&ids, current).to_owned())
    }

    fn default_value(&self, id: &str) -> Value {
        if self.is_flag(id) {
            Value::Bool(true)
        } else {
            Value::from(1.)
        }
    }

    pub fn add_variable(&mut self) {
        let number = self.variables.len() + 1;
        self.variables.push(Variable {
            id: crate::edits::new_id("var"),
            name: format!("Variable {number}"),
            r#type: "number".to_owned(),
            initial_value: Value::from(0.),
            ..Variable::default()
        });
    }

    /// Removes a variable and every rule that read or wrote it.
    pub fn remove_variable(&mut self, id: &str) {
        self.variables.retain(|v| v.id != id);
        for choice in self.nodes.iter_mut().flat_map(|n| &mut n.choices) {
            choice.effects.retain(|e| e.variable_id != id);
            if let Some(group) = &mut choice.condition {
                group.clauses.retain(|c| c.variable_id != id);
                if group.clauses.is_empty() {
                    choice.condition = None;
                }
            }
        }
    }

    /// Turns a number into a flag or back. Rules on it no longer fit, so they go.
    pub fn switch_kind(&mut self, index: usize) {
        let Some(mut variable) = self.variables.get(index).cloned() else {
            return;
        };
        self.remove_variable(&variable.id);
        let flag = variable.r#type != "boolean";
        variable.r#type = if flag { "boolean" } else { "number" }.to_owned();
        variable.initial_value = if flag {
            Value::Bool(false)
        } else {
            Value::from(0.)
        };
        (variable.min, variable.max) = (None, None);
        self.variables.insert(index, variable);
    }

    pub fn step_initial(&mut self, index: usize, by: f64) {
        if let Some(variable) = self.variables.get_mut(index) {
            variable.initial_value = match variable.initial_value.as_bool() {
                Some(on) => Value::Bool(!on),
                None => bounded(variable, variable.initial_value.as_f64().unwrap_or(0.) + by),
            };
        }
    }

    pub fn add_clause(&self, choice: &mut Choice) {
        let Some(id) = self.next_variable("") else {
            return;
        };
        let value = self.default_value(&id);
        let op = if self.is_flag(&id) { "eq" } else { "gte" };
        let group = choice.condition.get_or_insert_with(|| Condition {
            mode: "all".to_owned(),
            clauses: Vec::new(),
        });
        group.clauses.push(Clause {
            variable_id: id,
            op: op.to_owned(),
            value,
        });
    }

    pub fn next_clause_variable(&self, choice: &mut Choice, at: usize) {
        let Some(clause) = choice
            .condition
            .as_mut()
            .and_then(|g| g.clauses.get_mut(at))
        else {
            return;
        };
        let Some(id) = self.next_variable(&clause.variable_id) else {
            return;
        };
        if self.is_flag(&id) != self.is_flag(&clause.variable_id) {
            clause.value = self.default_value(&id);
            clause.op = "eq".to_owned();
        }
        clause.variable_id = id;
    }

    pub fn next_clause_op(&self, choice: &mut Choice, at: usize) {
        let Some(clause) = choice
            .condition
            .as_mut()
            .and_then(|g| g.clauses.get_mut(at))
        else {
            return;
        };
        let ops: &[&str] = if self.is_flag(&clause.variable_id) {
            &["eq", "neq"]
        } else {
            &["eq", "neq", "gt", "gte", "lt", "lte"]
        };
        clause.op = after(ops, &clause.op).to_owned();
    }

    pub fn step_clause(&self, choice: &mut Choice, at: usize, by: f64) {
        let Some(clause) = choice
            .condition
            .as_mut()
            .and_then(|g| g.clauses.get_mut(at))
        else {
            return;
        };
        clause.value = match clause.value.as_bool() {
            Some(on) => Value::Bool(!on),
            None => Value::from(clause.value.as_f64().unwrap_or(0.) + by),
        };
    }

    pub fn add_effect(&self, choice: &mut Choice) {
        let Some(id) = self.next_variable("") else {
            return;
        };
        let value = self.default_value(&id);
        let op = if self.is_flag(&id) { "set" } else { "add" };
        choice.effects.push(Effect {
            variable_id: id,
            op: op.to_owned(),
            value: Some(value),
        });
    }

    pub fn next_effect_variable(&self, choice: &mut Choice, at: usize) {
        let Some(effect) = choice.effects.get_mut(at) else {
            return;
        };
        let Some(id) = self.next_variable(&effect.variable_id) else {
            return;
        };
        if self.is_flag(&id) != self.is_flag(&effect.variable_id) {
            effect.value = Some(self.default_value(&id));
            effect.op = "set".to_owned();
        }
        effect.variable_id = id;
    }

    pub fn next_effect_op(&self, choice: &mut Choice, at: usize) {
        let Some(effect) = choice.effects.get_mut(at) else {
            return;
        };
        let flag = self.is_flag(&effect.variable_id);
        let ops: &[&str] = if flag {
            &["set", "toggle"]
        } else {
            &["set", "add", "sub"]
        };
        effect.op = after(ops, &effect.op).to_owned();
        if effect.op == "toggle" {
            effect.value = None;
        } else if effect.value.is_none() {
            effect.value = Some(self.default_value(&effect.variable_id));
        }
    }

    pub fn step_effect(&self, choice: &mut Choice, at: usize, by: f64) {
        let Some(value) = choice.effects.get_mut(at).and_then(|e| e.value.as_mut()) else {
            return;
        };
        *value = match value.as_bool() {
            Some(on) => Value::Bool(!on),
            None => Value::from(value.as_f64().unwrap_or(0.) + by),
        };
    }
}

/// What a validation finding means, in the original's English wording. The
/// server's own messages are Chinese.
pub fn issue_text(code: &str) -> &'static str {
    match code {
        "missing_entry" => "Choose an entry scene.",
        "dangling_target" => "Connect this route to an existing scene.",
        "dead_end" => "Add an exit or mark this scene as an ending.",
        "unreachable_ending" => "Check the choices and conditions leading to this ending.",
        "unreachable_node" => "Check the incoming routes and conditions.",
        "unsatisfiable_condition" => "Check variable limits, effects and branch order.",
        "missing_media" => "Bind a video, image or storyboard.",
        "unconfirmed_placeholder" => "Confirm the placeholder or replace the media.",
        "timing_out_of_bounds" => "Move the trigger inside the clip.",
        "illegal_cycle" => "Break the loop. Use retries for QTE challenges.",
        "invalid_interaction" => "Check the interaction settings and choice positions.",
        _ => "Check this scene.",
    }
}

pub fn holds(condition: Option<&Condition>, variables: &Variables) -> bool {
    let Some(group) = condition else {
        return true;
    };
    let test = |clause: &Clause| {
        let Some(current) = variables.get(&clause.variable_id) else {
            return false;
        };
        if let (Some(a), Some(b)) = (current.as_bool(), clause.value.as_bool()) {
            return match clause.op.as_str() {
                "eq" => a == b,
                "neq" => a != b,
                _ => false,
            };
        }
        let (Some(a), Some(b)) = (current.as_f64(), clause.value.as_f64()) else {
            return false;
        };
        match clause.op.as_str() {
            "eq" => a == b,
            "neq" => a != b,
            "gt" => a > b,
            "gte" => a >= b,
            "lt" => a < b,
            "lte" => a <= b,
            _ => false,
        }
    };
    if group.mode == "any" {
        group.clauses.iter().any(test)
    } else {
        group.clauses.iter().all(test)
    }
}

fn bounded(definition: &Variable, value: f64) -> Value {
    let low = definition.min.unwrap_or(f64::NEG_INFINITY);
    let high = definition.max.unwrap_or(f64::INFINITY);
    Value::from(high.min(low.max(value)))
}

pub fn initial_variables(definitions: &[Variable]) -> Variables {
    definitions
        .iter()
        .map(|d| {
            let value = if d.r#type == "boolean" {
                Value::Bool(d.initial_value == Value::Bool(true))
            } else {
                bounded(d, d.initial_value.as_f64().unwrap_or(0.))
            };
            (d.id.clone(), value)
        })
        .collect()
}

fn apply(effects: &[Effect], variables: &mut Variables, definitions: &[Variable]) {
    for effect in effects {
        let Some(definition) = definitions.iter().find(|d| d.id == effect.variable_id) else {
            continue;
        };
        let current = variables
            .get(&effect.variable_id)
            .unwrap_or(&definition.initial_value);
        let value = effect.value.as_ref();
        let next = if definition.r#type == "boolean" {
            match effect.op.as_str() {
                "toggle" => Some(Value::Bool(current != &Value::Bool(true))),
                "set" => value.and_then(Value::as_bool).map(Value::Bool),
                _ => None,
            }
        } else {
            match (current.as_f64(), value.and_then(Value::as_f64)) {
                (Some(now), Some(by)) => match effect.op.as_str() {
                    "set" => Some(bounded(definition, by)),
                    "add" => Some(bounded(definition, now + by)),
                    "sub" => Some(bounded(definition, now - by)),
                    _ => None,
                },
                _ => None,
            }
        };
        if let Some(next) = next {
            variables.insert(effect.variable_id.clone(), next);
        }
    }
}

pub fn event<'a>(node: &'a Node, id: &str) -> Option<&'a Value> {
    node.events.iter().find(|e| e["id"] == id)
}

fn effects_of(value: &Value) -> Vec<Effect> {
    serde_json::from_value(value["effects"].clone()).unwrap_or_default()
}

/// What the player is waiting for.
#[derive(Clone, Debug, PartialEq)]
pub enum Waiting {
    /// The clip is running; `finish_clip` moves on.
    Clip,
    Choice,
    /// A quick-time prompt, by event id.
    Qte(String),
    Ended,
}

/// One play-through.
#[derive(Clone, Debug)]
pub struct Play {
    pub node_id: String,
    pub variables: Variables,
    pub waiting: Waiting,
    /// Text the last choice asked to show.
    pub feedback: Option<String>,
    /// Scenes seen, with the variables each was entered with.
    pub path: Vec<(String, Variables)>,
    /// How far into the clip the player is.
    pub time_ms: f64,
    /// The hotspot now on screen, and whether it holds the clip.
    pub hotspot: Option<String>,
    pub held: bool,
    /// Failed tries at the quick-time prompt on screen.
    retries: u64,
    /// Events of this scene that have already happened.
    done: Vec<String>,
}

impl Play {
    pub fn start(story: &Story) -> Self {
        let mut play = Self {
            node_id: story.start_node_id.clone(),
            variables: initial_variables(&story.variables),
            waiting: Waiting::Clip,
            feedback: None,
            path: Vec::new(),
            time_ms: 0.,
            hotspot: None,
            held: false,
            retries: 0,
            done: Vec::new(),
        };
        let start = story.start_node_id.clone();
        play.enter(story, Some(&start), &[]);
        play
    }

    fn enter(&mut self, story: &Story, target: Option<&str>, effects: &[Effect]) -> bool {
        let Some(node) = target.and_then(|id| story.node(id)) else {
            return false;
        };
        apply(effects, &mut self.variables, &story.variables);
        self.node_id = node.id.clone();
        self.path.push((node.id.clone(), self.variables.clone()));
        self.waiting = if node.role == "ending" {
            Waiting::Ended
        } else {
            Waiting::Clip
        };
        self.done.clear();
        self.time_ms = 0.;
        self.hotspot = None;
        self.held = false;
        self.retries = 0;
        true
    }

    /// The choices to offer, with whether each can be taken.
    pub fn choices<'a>(&self, story: &'a Story) -> Vec<(&'a Choice, bool)> {
        let Some(node) = story.node(&self.node_id) else {
            return Vec::new();
        };
        node.choices
            .iter()
            .map(|c| (c, holds(c.condition.as_ref(), &self.variables)))
            .filter(|(c, open)| *open || c.locked_mode.as_deref() != Some("hidden"))
            .collect()
    }

    /// The clip has played to its end: run what is left, then ask or move on.
    pub fn finish_clip(&mut self, story: &Story) {
        let end = story
            .node(&self.node_id)
            .map_or(0., |node| node.media.duration_ms);
        // A hotspot that holds the clip is passed by when skipping ahead.
        for _ in 0..64 {
            let here = self.node_id.clone();
            self.advance(story, end, true);
            if !self.held || self.node_id != here {
                break;
            }
            self.resume();
        }
    }

    /// Lets a held clip run on, leaving the hotspot on screen.
    pub fn resume_if_held(&mut self) {
        self.held = false;
    }

    /// Lets the clip run on past a hotspot that held it.
    pub fn resume(&mut self) {
        self.held = false;
        self.hotspot = None;
    }

    /// The clip is at `time_ms`: run the events now due, and ask the
    /// scene's question when its moment has come.
    pub fn advance(&mut self, story: &Story, time_ms: f64, ended: bool) {
        if self.waiting != Waiting::Clip || self.held {
            return;
        }
        let Some(node) = story.node(&self.node_id) else {
            return;
        };
        self.time_ms = if ended {
            node.media.duration_ms
        } else {
            time_ms.clamp(0., node.media.duration_ms.max(0.))
        };
        let trigger = node.rest.get("choiceTrigger").unwrap_or(&Value::Null);
        let prompt_at = if trigger["mode"] == "at_time" {
            trigger["triggerAtMs"].as_f64().unwrap_or(0.)
        } else {
            f64::INFINITY
        };
        let at = |e: &Value| e["triggerAtMs"].as_f64().unwrap_or(0.);
        let mut events: Vec<&Value> = node
            .events
            .iter()
            .filter(|e| at(e) <= self.time_ms)
            .collect();
        events.sort_by(|a, b| at(a).total_cmp(&at(b)));
        for event in events {
            if at(event) > prompt_at && !self.choices(story).is_empty() {
                break;
            }
            let id = event["id"].as_str().unwrap_or_default().to_owned();
            if self.done.contains(&id) {
                continue;
            }
            self.done.push(id.clone());
            match event["kind"].as_str() {
                Some("variable_adjust") => {
                    apply(&effects_of(event), &mut self.variables, &story.variables);
                }
                Some("condition_route") => {
                    let branches = event["branches"].as_array().map(Vec::as_slice);
                    let branches = branches.unwrap_or_default();
                    let fallback = |b: &&Value| b["isFallback"].as_bool() == Some(true);
                    let met = |b: &&Value| {
                        let condition: Option<Condition> =
                            serde_json::from_value(b["condition"].clone()).ok();
                        !fallback(b) && holds(condition.as_ref(), &self.variables)
                    };
                    let branch = branches
                        .iter()
                        .find(met)
                        .or_else(|| branches.iter().find(fallback));
                    if let Some(branch) = branch {
                        let effects = effects_of(branch);
                        if self.enter(story, branch["targetNodeId"].as_str(), &effects) {
                            return;
                        }
                        apply(&effects, &mut self.variables, &story.variables);
                    }
                }
                Some("qte") if event["qte"].is_object() => {
                    self.waiting = Waiting::Qte(id);
                    self.time_ms = at(event);
                    return;
                }
                Some("hotspot") if event["hotspot"].is_object() => {
                    self.hotspot = Some(id);
                    if event["pauseClip"].as_bool() == Some(true) {
                        self.held = true;
                        self.time_ms = at(event);
                        return;
                    }
                }
                _ => {}
            }
        }
        let over = self.hotspot.as_ref().is_some_and(|id| {
            event(node, id)
                .and_then(|e| e["endAtMs"].as_f64())
                .is_some_and(|end| self.time_ms > end)
        });
        if over {
            self.hotspot = None;
        }
        if (ended || self.time_ms >= prompt_at) && !self.choices(story).is_empty() {
            self.waiting = Waiting::Choice;
            self.hotspot = None;
        } else if ended
            && (node.role == "ending" || !self.enter(story, node.next_node_id.as_deref(), &[]))
        {
            self.waiting = Waiting::Ended;
        }
    }

    /// The hotspot on screen was clicked.
    pub fn click_hotspot(&mut self, story: &Story) {
        let Some(hotspot) = self
            .hotspot
            .as_ref()
            .zip(story.node(&self.node_id))
            .and_then(|(id, node)| event(node, id))
            .map(|e| &e["hotspot"])
        else {
            return;
        };
        let effects = effects_of(hotspot);
        let feedback = hotspot["feedbackText"].as_str().map(str::to_owned);
        if !self.enter(story, hotspot["targetNodeId"].as_str(), &effects) {
            apply(&effects, &mut self.variables, &story.variables);
            self.resume();
        }
        self.feedback = feedback;
    }

    /// The time to choose ran out.
    pub fn timeout(&mut self, story: &Story) {
        if self.waiting != Waiting::Choice {
            return;
        }
        let Some(node) = story.node(&self.node_id) else {
            return;
        };
        let trigger = node.rest.get("choiceTrigger").unwrap_or(&Value::Null);
        let choice = node
            .choices
            .iter()
            .find(|c| Some(c.id.as_str()) == trigger["timeoutChoiceId"].as_str())
            .filter(|c| holds(c.condition.as_ref(), &self.variables));
        let target = match choice {
            Some(choice) => choice.target_node_id.as_deref(),
            None => trigger["timeoutTargetNodeId"].as_str(),
        };
        let effects = choice.map(|c| c.effects.as_slice()).unwrap_or_default();
        let feedback = choice.and_then(|c| c.feedback_text.clone());
        if self.enter(story, target, effects) {
            self.feedback = feedback;
        }
    }

    pub fn choose(&mut self, story: &Story, choice_id: &str) {
        if self.waiting != Waiting::Choice {
            return;
        }
        let open = self.choices(story);
        let Some((choice, true)) = open.into_iter().find(|(c, _)| c.id == choice_id) else {
            return;
        };
        let feedback = choice.feedback_text.clone();
        if self.enter(story, choice.target_node_id.as_deref(), &choice.effects) {
            self.feedback = feedback;
        }
    }

    pub fn answer_qte(&mut self, story: &Story, success: bool) {
        let Waiting::Qte(id) = &self.waiting else {
            return;
        };
        let event = story
            .node(&self.node_id)
            .and_then(|n| n.events.iter().find(|e| e["id"] == id.as_str()));
        let Some(qte) = event.map(|e| &e["qte"]) else {
            return;
        };
        // A failed try may be repeated as often as the prompt allows.
        if !success && self.retries < qte["maxRetries"].as_u64().unwrap_or(0) {
            self.retries += 1;
            return;
        }
        let (target, effects) = if success {
            ("successTargetNodeId", "successEffects")
        } else {
            ("failTargetNodeId", "failEffects")
        };
        let effects: Vec<Effect> = serde_json::from_value(qte[effects].clone()).unwrap_or_default();
        if !self.enter(story, qte[target].as_str(), &effects) {
            self.waiting = Waiting::Clip;
        }
    }

    /// Goes back to the previous scene with the variables it started with.
    pub fn rewind(&mut self, story: &Story) {
        if self.path.len() < 2 {
            return;
        }
        self.path.pop();
        let Some((id, variables)) = self.path.pop() else {
            return;
        };
        self.variables = variables;
        self.feedback = None;
        self.enter(story, Some(&id), &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn story() -> Story {
        serde_json::from_value(json!({
            "id": "s", "projectId": "p", "title": "t", "aspectRatio": "16:9",
            "startNodeId": "a", "storyVersion": 3,
            "variables": [{"id": "trust", "name": "Trust", "type": "number",
                           "initialValue": 1, "min": 0, "max": 2}],
            "nodes": [
                {"id": "a", "title": "A", "role": "main", "choices": [
                    {"id": "kind", "label": "Kind", "targetNodeId": "b",
                     "effects": [{"variableId": "trust", "op": "add", "value": 5}]},
                    {"id": "secret", "label": "Secret", "targetNodeId": "b", "lockedMode": "hidden",
                     "condition": {"mode": "all", "clauses":
                        [{"variableId": "trust", "op": "gte", "value": 2}]}}
                ]},
                {"id": "b", "title": "B", "role": "main", "choices": [], "events": [
                    {"id": "route", "kind": "condition_route", "triggerAtMs": 0, "branches": [
                        {"id": "x", "targetNodeId": "good", "condition": {"mode": "all", "clauses":
                            [{"variableId": "trust", "op": "gte", "value": 2}]}},
                        {"id": "y", "targetNodeId": "a", "isFallback": true}
                    ]}
                ], "media": {"kind": "video", "durationMs": 1000}},
                {"id": "good", "title": "Good", "role": "ending", "choices": []}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn choices_apply_effects_and_routes_follow_them() {
        let story = story();
        let mut play = Play::start(&story);
        assert_eq!(play.choices(&story).len(), 1);
        play.finish_clip(&story);
        assert_eq!(play.waiting, Waiting::Choice);
        play.choose(&story, "kind");
        assert_eq!(play.variables["trust"], json!(2.0));
        assert_eq!(play.node_id, "b");
        play.finish_clip(&story);
        assert_eq!(
            (play.node_id.as_str(), &play.waiting),
            ("good", &Waiting::Ended)
        );
        play.rewind(&story);
        assert_eq!(play.node_id, "b");
    }

    #[test]
    fn the_clock_brings_hotspots_questions_and_prompts() {
        let story: Story = serde_json::from_value(json!({
            "startNodeId": "a",
            "variables": [{"id": "seen", "name": "Seen", "type": "number", "initialValue": 0}],
            "nodes": [
                {"id": "a", "role": "main", "media": {"kind": "video", "durationMs": 8000},
                 "choiceTrigger": {"mode": "at_time", "triggerAtMs": 6000,
                                   "countdownMs": 3000, "timeoutTargetNodeId": "b"},
                 "choices": [{"id": "go", "label": "Go", "targetNodeId": "b"}],
                 "events": [
                    {"id": "h", "kind": "hotspot", "triggerAtMs": 1000, "endAtMs": 2000,
                     "hotspot": {"label": "Look",
                        "effects": [{"variableId": "seen", "op": "add", "value": 1}]}},
                    {"id": "p", "kind": "hotspot", "triggerAtMs": 3000, "pauseClip": true,
                     "hotspot": {"label": "Stop"}}
                 ]},
                {"id": "b", "role": "main", "media": {"kind": "video", "durationMs": 4000},
                 "choices": [], "events": [
                    {"id": "q", "kind": "qte", "triggerAtMs": 500, "qte": {"maxRetries": 1,
                     "successTargetNodeId": "a", "failTargetNodeId": "end"}}
                 ]},
                {"id": "end", "role": "ending", "choices": []}
            ]
        }))
        .unwrap();
        let mut play = Play::start(&story);
        play.advance(&story, 1500., false);
        assert_eq!((play.hotspot.as_deref(), play.held), (Some("h"), false));
        play.click_hotspot(&story);
        assert_eq!(play.variables["seen"], json!(1.0));
        play.advance(&story, 2500., false);
        assert_eq!(play.hotspot, None);
        play.advance(&story, 3500., false);
        assert_eq!((play.time_ms, play.held), (3000., true));
        play.resume();
        play.advance(&story, 6100., false);
        assert_eq!(play.waiting, Waiting::Choice);
        play.timeout(&story);
        assert_eq!(play.node_id, "b");
        play.advance(&story, 900., false);
        assert_eq!(play.waiting, Waiting::Qte("q".into()));
        play.answer_qte(&story, false);
        assert_eq!(play.waiting, Waiting::Qte("q".into()));
        play.answer_qte(&story, false);
        assert_eq!(
            (play.node_id.as_str(), play.waiting),
            ("end", Waiting::Ended)
        );
    }

    #[test]
    fn removing_a_scene_unlinks_it_and_keeps_unknown_fields() {
        let mut story = story();
        story.remove_node("b");
        assert_eq!(story.nodes.len(), 2);
        assert!(
            story.nodes[0]
                .choices
                .iter()
                .all(|c| c.target_node_id.is_none())
        );
        story.remove_node("a");
        assert_eq!(story.nodes.len(), 2);
        let value = serde_json::to_value(&story).unwrap();
        assert_eq!(value["storyVersion"], 3);
        assert!(value["nodes"][0]["choices"][0]["targetNodeId"].is_null());
    }

    #[test]
    fn rules_are_built_and_follow_their_variable() {
        let mut story = Story::default();
        story.add_variable();
        let mut choice = Choice::default();
        story.add_clause(&mut choice);
        story.add_effect(&mut choice);
        story.next_clause_op(&mut choice, 0);
        story.step_effect(&mut choice, 0, 2.);
        let group = choice.condition.clone().unwrap();
        assert_eq!(group.clauses[0].op, "lt");
        assert_eq!(choice.effects[0].value, Some(Value::from(3.)));
        let mut variables = initial_variables(&story.variables);
        assert!(holds(Some(&group), &variables));
        apply(&choice.effects, &mut variables, &story.variables);
        assert!(!holds(Some(&group), &variables));
        story.nodes.push(Node {
            choices: vec![choice],
            ..Node::default()
        });
        story.switch_kind(0);
        assert_eq!(story.variables[0].r#type, "boolean");
        assert!(story.nodes[0].choices[0].condition.is_none());
        assert!(story.nodes[0].choices[0].effects.is_empty());
    }
}

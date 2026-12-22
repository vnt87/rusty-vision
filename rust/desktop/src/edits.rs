//! Canvas changes as data, so they can be replayed on a newer server copy.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::model::{Canvas, Edge, Node, Object, Position, Specs};

#[derive(Clone, Debug)]
pub enum Edit {
    Add(Node),
    Move(String, Position),
    Set(String, &'static str, Value),
    Remove(String),
    Connect(Edge),
    Disconnect(String),
}

impl Edit {
    pub fn apply(&self, canvas: &mut Canvas) {
        match self {
            Self::Add(node) => {
                if canvas.nodes.iter().all(|n| n.id != node.id) {
                    canvas.nodes.push(node.clone());
                }
            }
            Self::Move(id, position) => {
                if let Some(node) = canvas.nodes.iter_mut().find(|n| &n.id == id) {
                    node.position = *position;
                }
            }
            Self::Set(id, key, value) => {
                if let Some(node) = canvas.nodes.iter_mut().find(|n| &n.id == id) {
                    if value.is_null() {
                        node.data.remove(*key);
                    } else {
                        node.data.insert((*key).to_owned(), value.clone());
                    }
                }
            }
            Self::Remove(id) => {
                canvas.nodes.retain(|n| &n.id != id);
                canvas.edges.retain(|e| &e.source != id && &e.target != id);
            }
            Self::Disconnect(id) => canvas.edges.retain(|e| &e.id != id),
            Self::Connect(edge) => {
                let exists = |id: &str| canvas.nodes.iter().any(|n| n.id == id);
                if exists(&edge.source)
                    && exists(&edge.target)
                    && canvas.edges.iter().all(|e| {
                        (&e.source, &e.target, &e.target_handle)
                            != (&edge.source, &edge.target, &edge.target_handle)
                    })
                {
                    canvas.edges.push(edge.clone());
                }
            }
        }
    }
}

/// Node fields the user sets. Undo restores these and leaves generated results.
pub const USER_KEYS: [&str; 13] = [
    "label",
    "prompt",
    "model",
    "providerId",
    "mode",
    "aspectRatio",
    "resolution",
    "duration",
    "batchCount",
    "generateAudio",
    "voiceId",
    "presets",
    "inputAssets",
];

/// The edits that turn `from` back into the arrangement of `to`.
pub fn restore(from: &Canvas, to: &Canvas) -> Vec<Edit> {
    let mut edits = Vec::new();
    for node in &from.nodes {
        if to.nodes.iter().all(|n| n.id != node.id) {
            edits.push(Edit::Remove(node.id.clone()));
        }
    }
    for wanted in &to.nodes {
        let Some(node) = from.nodes.iter().find(|n| n.id == wanted.id) else {
            edits.push(Edit::Add(wanted.clone()));
            continue;
        };
        if node.position != wanted.position {
            edits.push(Edit::Move(node.id.clone(), wanted.position));
        }
        for key in USER_KEYS {
            if node.data.get(key) != wanted.data.get(key) {
                let value = wanted.data.get(key).cloned().unwrap_or(Value::Null);
                edits.push(Edit::Set(node.id.clone(), key, value));
            }
        }
    }
    for edge in &from.edges {
        if to.edges.iter().all(|e| e.id != edge.id) {
            edits.push(Edit::Disconnect(edge.id.clone()));
        }
    }
    for edge in &to.edges {
        if from.edges.iter().all(|e| e.id != edge.id) {
            edits.push(Edit::Connect(edge.clone()));
        }
    }
    edits
}

/// A copy of a node beside the original, without its results or job state.
pub fn duplicate(node: &Node) -> Node {
    let mut copy = node.clone();
    copy.id = new_id(&node.kind);
    copy.position.x += 40.0;
    copy.position.y += 40.0;
    copy.data
        .retain(|key, _| USER_KEYS.contains(&key.as_str()) || key == "nodeType");
    // A shot's links belong to the original's nodes.
    if let Some(mut shots) = node.data.get("scriptShots").cloned() {
        for shot in shots.as_array_mut().into_iter().flatten() {
            if let Some(shot) = shot.as_object_mut() {
                for link in ["imageNodeId", "videoNodeId", "audioNodeId"] {
                    shot.remove(link);
                }
            }
        }
        copy.data.insert("scriptShots".into(), shots);
    }
    copy.data.insert("status".into(), json!("idle"));
    copy
}

/// Copies of several nodes, joined among themselves as the originals are.
pub fn duplicate_all(canvas: &Canvas, nodes: &[Node]) -> Vec<Edit> {
    let copies: Vec<_> = nodes.iter().map(|n| (&n.id, duplicate(n))).collect();
    let copy_of = |id: &str| {
        let found = copies.iter().find(|(original, _)| original.as_str() == id);
        found.map(|(_, copy)| copy.id.clone())
    };
    let mut edits: Vec<_> = copies.iter().map(|(_, c)| Edit::Add(c.clone())).collect();
    for edge in &canvas.edges {
        if let (Some(source), Some(target)) = (copy_of(&edge.source), copy_of(&edge.target)) {
            edits.push(Edit::Connect(Edge {
                id: new_id("edge"),
                source,
                target,
                ..edge.clone()
            }));
        }
    }
    edits
}

/// The nodes of the given size that the rectangle between two corners touches.
pub fn touching(canvas: &Canvas, a: (f64, f64), b: (f64, f64), size: (f64, f64)) -> Vec<String> {
    let (left, right) = (a.0.min(b.0), a.0.max(b.0));
    let (top, bottom) = (a.1.min(b.1), a.1.max(b.1));
    canvas
        .nodes
        .iter()
        .filter(|n| {
            let at = n.position;
            at.x <= right && at.x + size.0 >= left && at.y <= bottom && at.y + size.1 >= top
        })
        .map(|n| n.id.clone())
        .collect()
}

/// Lays the nodes out left to right, each after everything that feeds it.
pub fn arrange(canvas: &Canvas, step: (f64, f64)) -> Vec<Edit> {
    let mut depth: HashMap<&str, usize> = HashMap::new();
    // One pass per node settles any chain, and stops on a loop.
    for _ in 0..canvas.nodes.len() {
        for edge in &canvas.edges {
            let after = depth.get(edge.source.as_str()).copied().unwrap_or(0) + 1;
            let target = depth.entry(&edge.target).or_insert(0);
            *target = (*target).max(after.min(canvas.nodes.len()));
        }
    }
    let linked = |id: &str| {
        canvas
            .edges
            .iter()
            .any(|e| e.source == id || e.target == id)
    };
    let mut nodes: Vec<_> = canvas.nodes.iter().collect();
    // Column by column; within one, in the order of what feeds each node,
    // then as the person had them from top to bottom.
    let column_of = |node: &Node| depth.get(node.id.as_str()).copied().unwrap_or(0);
    nodes.sort_by(|a, b| {
        column_of(a)
            .cmp(&column_of(b))
            .then(a.position.y.total_cmp(&b.position.y))
            .then(a.position.x.total_cmp(&b.position.x))
    });
    let mut rows: HashMap<usize, usize> = HashMap::new();
    let mut placed: HashMap<&str, usize> = HashMap::new();
    let mut moves = Vec::new();
    let columns = nodes.iter().map(|n| column_of(n)).max().unwrap_or(0);
    let mut lowest = 0;
    for column in 0..=columns {
        let mut here: Vec<_> = nodes
            .iter()
            .filter(|n| column_of(n) == column && linked(&n.id))
            .collect();
        let source_row = |id: &str| {
            let sources = canvas.edges.iter().filter(|e| e.target == id);
            sources
                .filter_map(|e| placed.get(e.source.as_str()).copied())
                .min()
                .unwrap_or(usize::MAX)
        };
        here.sort_by_key(|n| source_row(&n.id));
        for node in here {
            let row = rows.entry(column).or_insert(0);
            moves.push((*node, column, *row));
            placed.insert(&node.id, *row);
            *row += 1;
            lowest = lowest.max(*row);
        }
    }
    // Nodes on their own sit in rows below, four across.
    for (index, node) in nodes.iter().filter(|n| !linked(&n.id)).enumerate() {
        moves.push((*node, index % 4, lowest + index / 4));
    }
    moves
        .into_iter()
        .filter_map(|(node, column, row)| {
            let to = Position {
                x: column as f64 * step.0,
                y: row as f64 * step.1,
            };
            (to != node.position).then(|| Edit::Move(node.id.clone(), to))
        })
        .collect()
}

pub fn new_id(prefix: &str) -> String {
    use std::{
        sync::atomic::{AtomicU32, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    format!(
        "{prefix}-{millis:x}-{:x}",
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

pub fn new_node(kind: &str, position: Position) -> Node {
    let label = match kind {
        "text" => "Text",
        "image" => "Image",
        "video" => "Video",
        "editor" => "Video editor",
        "stage3d" => "3D stage",
        "script" => "Script",
        _ => "Audio",
    };
    let mut data = Object::new();
    data.insert("label".into(), json!(label));
    data.insert("nodeType".into(), json!(kind));
    data.insert("status".into(), json!("idle"));
    data.insert("prompt".into(), json!(""));
    Node {
        id: new_id(kind),
        kind: kind.to_owned(),
        position,
        data,
        rest: Object::new(),
    }
}

/// The space between a shot's picture and its clip, and between shot rows.
const SHOT_STEP: (f64, f64) = (380.0, 280.0);

/// Image and video nodes for each shot that has none, placed right of the
/// script node, and the shots with their new links.
pub fn shot_nodes(script: &Node, shots: &[Value]) -> (Vec<Edit>, Vec<Value>) {
    let mut edits = Vec::new();
    let mut linked = shots.to_vec();
    for (row, value) in linked.iter_mut().enumerate() {
        let Some(shot) = value.as_object_mut() else {
            continue;
        };
        if shot.contains_key("imageNodeId") || shot.contains_key("videoNodeId") {
            continue;
        }
        let text = |key: &str| shot.get(key).and_then(Value::as_str).unwrap_or("").trim();
        let visual = [text("visualPrompt"), text("scene"), text("title")]
            .into_iter()
            .find(|t| !t.is_empty())
            .unwrap_or("")
            .to_owned();
        let motion = match text("motionPrompt") {
            "" => visual.clone(),
            motion => motion.to_owned(),
        };
        let seconds = shot.get("durationSec").and_then(Value::as_f64);
        let at = |column: f64| Position {
            x: script.position.x + SHOT_STEP.0 * column,
            y: script.position.y + SHOT_STEP.1 * row as f64,
        };
        let mut image = new_node("image", at(1.0));
        let mut video = new_node("video", at(2.0));
        for (node, what, prompt) in [
            (&mut image, "picture", visual),
            (&mut video, "clip", motion),
        ] {
            let label = format!("Shot {} {what}", row + 1);
            node.data.insert("label".into(), json!(label));
            node.data.insert("prompt".into(), json!(prompt));
        }
        video.data.insert("mode".into(), json!("image-to-video"));
        if let Some(seconds) = seconds {
            video.data.insert("duration".into(), json!(seconds));
        }
        shot.insert("imageNodeId".into(), json!(image.id));
        shot.insert("videoNodeId".into(), json!(video.id));
        let edge = Edge {
            id: new_id("edge"),
            source: image.id.clone(),
            target: video.id.clone(),
            source_handle: Some("out_image".into()),
            target_handle: Some("first_frame".into()),
            rest: Object::new(),
        };
        edits.extend([Edit::Add(image), Edit::Add(video), Edit::Connect(edge)]);
    }
    (edits, linked)
}

/// A prompt with `@[name]` added, taking the place of a just typed `@`.
pub fn mention(prompt: &str, name: &str) -> String {
    let before = prompt.strip_suffix('@').unwrap_or(prompt);
    let gap = if before.is_empty() || before.ends_with(char::is_whitespace) {
        ""
    } else {
        " "
    };
    // A bracket or newline would end the mention early.
    let name = name.replace([']', '\r', '\n'], " ");
    format!("{before}{gap}@[{name}] ")
}

/// A setting of a node that its model does not offer.
#[derive(Debug, PartialEq)]
pub struct Unsupported {
    pub key: &'static str,
    pub current: String,
    pub offered: Vec<Value>,
}

pub fn unsupported(node: &Node, specs: &Specs) -> Vec<Unsupported> {
    let mut found = Vec::new();
    for (key, offered) in [
        ("aspectRatio", &specs.ratios),
        ("resolution", &specs.resolutions),
    ] {
        let current = node.text(key);
        // An unset value leaves the choice to the server.
        if !current.is_empty() && !offered.is_empty() && !offered.iter().any(|o| o == current) {
            found.push(Unsupported {
                key,
                current: current.to_owned(),
                offered: offered.iter().map(|o| json!(o)).collect(),
            });
        }
    }
    if let Some(current) = node.number("duration")
        && !specs.durations.is_empty()
        && !specs.durations.contains(&current)
    {
        found.push(Unsupported {
            key: "duration",
            current: format!("{current}s"),
            offered: specs.durations.iter().map(|d| json!(d)).collect(),
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_set_values_the_model_lacks_are_flagged() {
        let mut node = new_node("video", Position::default());
        let specs = Specs {
            ratios: vec!["16:9".into()],
            resolutions: Vec::new(),
            durations: vec![5.0, 10.0],
        };
        node.data.insert("aspectRatio".into(), json!("16:9"));
        node.data.insert("resolution".into(), json!("8k"));
        node.data.insert("duration".into(), json!(5));
        assert!(unsupported(&node, &specs).is_empty());
        node.data.insert("aspectRatio".into(), json!("1:1"));
        node.data.insert("duration".into(), json!(7));
        let found = unsupported(&node, &specs);
        let keys: Vec<_> = found.iter().map(|u| (u.key, u.current.as_str())).collect();
        assert_eq!(keys, [("aspectRatio", "1:1"), ("duration", "7s")]);
    }

    #[test]
    fn mentions_replace_the_typed_sign_and_stay_well_formed() {
        assert_eq!(mention("", "Hero"), "@[Hero] ");
        assert_eq!(mention("Follow @", "Hero"), "Follow @[Hero] ");
        assert_eq!(mention("Follow", "a]b"), "Follow @[a b] ");
    }

    #[test]
    fn restore_undoes_user_changes_and_keeps_results() {
        let mut before = Canvas::default();
        let a = new_node("text", Position::default());
        let b = new_node("image", Position::default());
        before.nodes = vec![a.clone(), b.clone()];
        before.edges = vec![Edge {
            id: "e".into(),
            source: a.id.clone(),
            target: b.id.clone(),
            source_handle: None,
            target_handle: Some("prompt".into()),
            rest: Object::new(),
        }];
        let mut after = before.clone();
        for edit in [
            Edit::Remove(a.id.clone()),
            Edit::Set(b.id.clone(), "aspectRatio", json!("1:1")),
            Edit::Set(b.id.clone(), "status", json!("completed")),
        ] {
            edit.apply(&mut after);
        }
        for edit in restore(&after, &before) {
            edit.apply(&mut after);
        }
        assert_eq!(after.nodes.len(), 2);
        assert_eq!(after.edges.len(), 1);
        let restored = after.nodes.iter().find(|n| n.id == b.id).unwrap();
        assert!(!restored.data.contains_key("aspectRatio"));
        assert_eq!(restored.text("status"), "completed");
        assert_ne!(duplicate(restored).id, restored.id);
        assert_eq!(duplicate(restored).text("status"), "idle");
    }

    #[test]
    fn replaying_edits_keeps_server_changes() {
        let mut server: Canvas = serde_json::from_value(json!({
            "id": "c", "name": "n", "revision": "r2", "consistencyLock": { "on": true },
            "nodes": [{ "id": "a", "type": "image", "position": { "x": 0, "y": 0 },
                        "width": 320, "data": { "status": "completed" } }],
            "edges": []
        }))
        .unwrap();
        for edit in [
            Edit::Move("a".into(), Position { x: 5.0, y: 6.0 }),
            Edit::Set("a".into(), "prompt", json!("a fox")),
        ] {
            edit.apply(&mut server);
        }
        let saved = serde_json::to_value(&server).unwrap();
        assert_eq!(saved["consistencyLock"]["on"], true);
        assert_eq!(saved["nodes"][0]["width"], 320);
        assert_eq!(saved["nodes"][0]["data"]["status"], "completed");
        assert_eq!(saved["nodes"][0]["data"]["prompt"], "a fox");
        assert_eq!(saved["nodes"][0]["position"]["x"], 5.0);
    }

    #[test]
    fn removing_a_node_removes_its_edges_and_blocks_reconnecting() {
        let mut canvas = Canvas::default();
        let a = new_node("text", Position::default());
        let b = new_node("image", Position::default());
        let edge = Edge {
            id: new_id("edge"),
            source: a.id.clone(),
            target: b.id.clone(),
            source_handle: None,
            target_handle: Some("prompt".into()),
            rest: Object::new(),
        };
        for edit in [
            Edit::Add(a.clone()),
            Edit::Add(b),
            Edit::Connect(edge.clone()),
        ] {
            edit.apply(&mut canvas);
        }
        Edit::Connect(edge.clone()).apply(&mut canvas);
        assert_eq!(canvas.edges.len(), 1);
        Edit::Remove(a.id).apply(&mut canvas);
        Edit::Connect(edge).apply(&mut canvas);
        assert!(canvas.edges.is_empty());
    }

    #[test]
    fn shots_become_linked_nodes_once() {
        let script = new_node("script", Position::default());
        let shots = vec![json!({ "visualPrompt": "a fox", "durationSec": 4 })];
        let (edits, linked) = shot_nodes(&script, &shots);
        let mut canvas = Canvas::default();
        for edit in &edits {
            edit.apply(&mut canvas);
        }
        assert_eq!((canvas.nodes.len(), canvas.edges.len()), (2, 1));
        assert_eq!(linked[0]["imageNodeId"], json!(canvas.nodes[0].id));
        assert_eq!(canvas.nodes[1].number("duration"), Some(4.0));
        assert!(shot_nodes(&script, &linked).0.is_empty());
    }

    #[test]
    fn a_group_is_boxed_and_copied_with_its_edges() {
        let mut canvas = Canvas::default();
        let a = new_node("image", Position::default());
        let b = new_node("video", Position { x: 500.0, y: 0.0 });
        canvas.nodes = vec![a.clone(), b.clone()];
        canvas.edges = vec![Edge {
            id: "e".into(),
            source: a.id.clone(),
            target: b.id.clone(),
            source_handle: None,
            target_handle: Some("first_frame".into()),
            rest: Object::new(),
        }];
        let size = (300.0, 200.0);
        assert_eq!(touching(&canvas, (-1.0, -1.0), (10.0, 10.0), size), [a.id]);
        assert_eq!(touching(&canvas, (600.0, 50.0), (0.0, 0.0), size).len(), 2);
        for edit in duplicate_all(&canvas, &canvas.nodes.clone()) {
            edit.apply(&mut canvas);
        }
        assert_eq!((canvas.nodes.len(), canvas.edges.len()), (4, 2));
        assert_eq!(canvas.edges[1].source, canvas.nodes[2].id);
    }

    #[test]
    fn arranging_puts_each_node_after_its_sources() {
        let mut canvas = Canvas::default();
        let a = new_node("text", Position::default());
        let b = new_node("image", Position::default());
        canvas.nodes = vec![b.clone(), a.clone()];
        canvas.edges = vec![Edge {
            id: "e".into(),
            source: a.id.clone(),
            target: b.id.clone(),
            source_handle: None,
            target_handle: None,
            rest: Object::new(),
        }];
        for edit in arrange(&canvas, (400., 280.)) {
            edit.apply(&mut canvas);
        }
        assert_eq!(canvas.nodes[0].position.x, 400.);
        assert_eq!(canvas.nodes[1].position.x, 0.);
        assert!(arrange(&canvas, (400., 280.)).is_empty());
        canvas.nodes.push(new_node("audio", Position::default()));
        for edit in arrange(&canvas, (400., 280.)) {
            edit.apply(&mut canvas);
        }
        assert_eq!(canvas.nodes[2].position, Position { x: 0., y: 280. });
    }
}

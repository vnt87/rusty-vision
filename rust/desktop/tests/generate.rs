//! Generates through the real server against a stand-in provider on this
//! machine, so nothing is sent out and nothing costs money.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    time::Duration,
};

use rustyvision::{
    api::{Api, Turn},
    edits::{Edit, new_node},
    model::{Job, Position},
    sidecar::{self, DataDirs},
    timeline::Timeline,
};
use serde_json::{Value, json};

/// A 1×1 PNG.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";

type Seen = Arc<Mutex<Vec<String>>>;

/// A tiny clip or tone, made with FFmpeg.
fn media(source: &str, format: &[&str]) -> Vec<u8> {
    let output = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", source])
        .args(format)
        .arg("pipe:1")
        .output()
        .expect("FFmpeg is needed for this test");
    assert!(output.status.success(), "{:?}", output.stderr);
    output.stdout
}

fn binary_reply(first: &str) -> Option<(&'static str, Vec<u8>)> {
    if first.contains("/content") {
        let mp4 = [
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "frag_keyframe+empty_moov",
            "-f",
            "mp4",
        ];
        return Some(("video/mp4", media("testsrc=d=1:s=320x180:r=24", &mp4)));
    }
    if first.contains("/audio/speech") {
        return Some(("audio/mpeg", media("sine=d=1", &["-f", "mp3"])));
    }
    None
}

/// What the stand-in writes when asked to break down or draft a story.
fn adaptation_reply(body: &str) -> Option<String> {
    if body.contains("Deeply break down") {
        let analysis = json!({
            "logline": "A fox finds a letter.",
            "characters": [{ "id": "char_1", "name": "Fox", "appearance": "red fur" }],
            "beats": [{ "stage": "hook", "summary": "The letter arrives.", "durationSec": 5 }],
            "suggestions": [{ "id": "sug_1", "title": "Night post", "hookPitch": "Who wrote it?" }],
        });
        return Some(analysis.to_string());
    }
    if !body.contains("adaptedTitle") {
        return None;
    }
    let draft = json!({
        "adaptedTitle": "Night post", "logline": "A letter at midnight.",
        "characters": [{ "id": "c1", "name": "Fox", "role": "lead", "description": "A fox",
                         "visualPrompt": "a red fox", "voiceStyle": "calm" }],
        "scenes": [{ "id": "s1", "name": "Forest", "description": "Snow",
                     "visualPrompt": "a snowy forest" }],
        "shots": [{ "index": 1, "title": "Arrival", "sceneId": "s1", "characterIds": ["c1"],
                    "durationSec": 4, "camera": "wide", "visualPrompt": "a fox finds a letter",
                    "motionPrompt": "slow push in", "dialogue": "Who sent this?",
                    "speakerName": "Fox" }],
    });
    Some(draft.to_string())
}

fn reply_to(first: &str, body: &str) -> (&'static str, String) {
    let json = "application/json";
    if first.contains("/videos") {
        let job = serde_json::json!({ "id": "vid1", "status": "completed", "progress": 100 });
        return (json, job.to_string());
    }
    if first.contains("/models") {
        let models = json!({ "data": [
            { "id": "gpt-4o-mini" }, { "id": "gpt-image-1" },
            { "id": "sora-2" }, { "id": "tts-1" }, { "id": "whisper-1" },
        ] });
        return (json, models.to_string());
    }
    if first.contains("/audio/transcriptions") {
        return (json, json!({ "text": "Make the fox run" }).to_string());
    }
    if first.contains("/images/") {
        return (json, json!({ "data": [{ "b64_json": PNG }] }).to_string());
    }
    if body.contains("write-the-shots") {
        let shots = json!({ "shots": [
            { "title": "Dawn", "scene": "A snowy forest", "visualPrompt": "a fox at dawn",
              "durationSec": 4 },
        ] });
        let reply = json!({ "choices": [{ "message":
            { "role": "assistant", "content": shots.to_string() } }] });
        return (json, reply.to_string());
    }
    if body.contains("\"stream\":true") {
        let chunk = |delta: Value, finish: Value| {
            let data = json!({
                "id": "c", "object": "chat.completion.chunk", "model": "gpt-4o-mini",
                "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
            });
            format!("data: {data}\n\n")
        };
        // "run-node:<id>." in the latest request asks for a tool call, once.
        let asked = body.rsplit_once("run-node:").and_then(|(_, rest)| {
            let (node, after) = rest.split_once('.')?;
            (!after.contains("\"role\":\"tool\"")).then(|| node.to_owned())
        });
        if let Some(node) = asked {
            let call = json!({ "role": "assistant", "tool_calls": [{
                "index": 0, "id": format!("call-{node}-{}", body.len()), "type": "function",
                "function": { "name": "opentv_run_node", "arguments": json!({ "nodeId": node }).to_string() },
            }] });
            let reply = chunk(call, Value::Null)
                + &chunk(json!({}), json!("tool_calls"))
                + "data: [DONE]\n\n";
            return ("text/event-stream", reply);
        }
        let text = json!({ "role": "assistant", "content": "Stand-in reply" });
        let reply =
            chunk(text, Value::Null) + &chunk(json!({}), json!("stop")) + "data: [DONE]\n\n";
        return ("text/event-stream", reply);
    }
    let content = adaptation_reply(body).unwrap_or_else(|| "Stand-in reply".to_owned());
    let message = json!({ "role": "assistant", "content": content });
    let chat = json!({
        "id": "c", "object": "chat.completion", "model": "gpt-4o-mini",
        "choices": [{ "index": 0, "message": message, "finish_reason": "stop" }],
    });
    (json, chat.to_string())
}

fn stand_in() -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let seen = Seen::default();
    let log = seen.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let log = log.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let body = String::from_utf8_lossy(&body);
                log.lock().unwrap().push(first.trim().to_owned());
                let (kind, reply) = binary_reply(&first).unwrap_or_else(|| {
                    let (kind, text) = reply_to(&first, &body);
                    (kind, text.into_bytes())
                });
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    reply.len()
                )
                .and_then(|()| stream.write_all(&reply));
            });
        }
    });
    (url, seen)
}

fn wait(api: &Api, project: &str, mut job: Job) -> Job {
    for _ in 0..120 {
        if job.finished() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
        job = api.job(project, &job.id).unwrap();
    }
    job
}

#[test]
fn nodes_generate_and_the_agent_replies() {
    let home = std::env::temp_dir().join(format!("rustyvision-generate-{}", std::process::id()));
    let dirs = DataDirs::under(&home);
    let (server, api) = sidecar::start_without_env_keys(&dirs).unwrap();
    let (url, seen) = stand_in();
    api.add_provider("stand-in", "Stand-in", &url).unwrap();
    api.save_provider("stand-in", "not-a-real-key", "").unwrap();
    println!("test: {:?}", api.test_provider("stand-in"));
    // The server takes an unknown id for a text model until told otherwise.
    api.declare_model("stand-in", "sora-2", "video").unwrap();
    let models = api.models().unwrap();
    println!(
        "models: {:?}",
        models
            .iter()
            .map(|m| (&m.id, &m.modality, &m.provider_id))
            .collect::<Vec<_>>()
    );

    let project = api.create_project("Generate").unwrap();
    let canvas_id = project.active_canvas_id.clone().unwrap();
    let mut canvas = api.canvas(&project.id, &canvas_id).unwrap();
    for (kind, model) in [
        ("image", "gpt-image-1"),
        ("text", "gpt-4o-mini"),
        ("video", "sora-2"),
        ("audio", "tts-1"),
    ] {
        let mut node = new_node(kind, Position::default());
        node.data.insert("prompt".into(), json!("a fox"));
        node.data.insert("model".into(), json!(model));
        node.data.insert("providerId".into(), json!("stand-in"));
        let id = node.id.clone();
        canvas = api
            .save_edits(&project.id, &canvas, &[Edit::Add(node)])
            .unwrap();
        let job = api.run_node(&project.id, &canvas, &id).unwrap();
        let job = wait(&api, &project.id, job);
        assert_eq!(
            job.status,
            "completed",
            "{kind}: {job:?} {:?}",
            seen.lock().unwrap()
        );
        canvas = api.canvas(&project.id, &canvas_id).unwrap();
        let node = canvas.nodes.iter().find(|n| n.id == id).unwrap();
        if kind == "text" {
            assert_eq!(node.text("outputText"), "Stand-in reply", "{:?}", node.data);
        } else {
            assert!(project.root_dir.join(node.output().unwrap()).is_file());
        }
    }

    let film = api.export_film(&project.id, &canvas_id).unwrap();
    let film = wait(&api, &project.id, film);
    assert_eq!(film.status, "completed", "film: {film:?}");
    assert!(
        api.assets(&project.id)
            .unwrap()
            .iter()
            .filter(|a| a.kind == "video")
            .count()
            >= 2,
        "no film among the assets"
    );

    api.save_settings(&json!({ "defaultModels": { "text": "gpt-4o-mini" } }))
        .unwrap();
    let session = api.create_session(&project.id, &canvas_id).unwrap();
    let hello = Turn {
        content: "Say hello".into(),
        ..Turn::default()
    };
    api.send_message(&project.id, &session.id, &canvas_id, &hello)
        .unwrap();
    let mut latest = api.session(&project.id, &session.id).unwrap();
    for _ in 0..60 {
        if !latest.busy() && latest.messages.len() > 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
        latest = api.session(&project.id, &session.id).unwrap();
    }
    assert!(
        latest
            .messages
            .iter()
            .any(|m| m.role == "assistant" && m.content.contains("Stand-in reply")),
        "state {} model {} error {:?} messages {:?} seen {:?}",
        latest.state,
        latest.model_id,
        latest.turn_error,
        latest.messages,
        seen.lock().unwrap()
    );

    // The video editor's export: two clips, one of them trimmed, and a subtitle.
    let files = api.assets(&project.id).unwrap();
    let clip = files.iter().find(|a| a.kind == "video").expect("no video");
    let seconds = api.media_seconds(&project.id, &clip.relative_path).unwrap();
    assert!(seconds > 0.5, "{seconds}");
    let mut timeline = Timeline::default();
    let first = timeline.add("one", &clip.relative_path, "video", Some(seconds));
    timeline.add("two", &clip.relative_path, "video", Some(seconds));
    timeline.trim(&first, true, -0.2);
    timeline.close_gaps();
    timeline.add_subtitle(0.1, "Hello");
    let node = rustyvision::edits::new_node("editor", Default::default());
    let canvas = api.canvas(&project.id, &canvas_id).unwrap();
    api.save_edits(&project.id, &canvas, &[Edit::Add(node.clone())])
        .unwrap();
    let export = api
        .export_timeline(&project.id, &canvas_id, &node.id, &timeline)
        .unwrap();
    let export = wait(&api, &project.id, export);
    assert_eq!(export.status, "completed", "timeline: {export:?}");

    // The check reads the film the editor node now holds.
    let canvas = api.canvas(&project.id, &canvas_id).unwrap();
    let exported = canvas.nodes.iter().find(|n| n.id == node.id).unwrap();
    let report = api
        .check_film(&project.id, &exported.output().expect("no export"))
        .unwrap();
    assert!(report.sheet_path.is_file(), "{report:?}");
    std::fs::remove_file(report.sheet_path).unwrap();

    // A script node writes shots, and the storyboard gives each its nodes.
    let mut script = rustyvision::edits::new_node("script", Default::default());
    for (key, value) in [
        ("prompt", "write-the-shots"),
        ("model", "gpt-4o-mini"),
        ("providerId", "stand-in"),
    ] {
        script.data.insert(key.into(), json!(value));
    }
    let canvas = api.canvas(&project.id, &canvas_id).unwrap();
    let canvas = api
        .save_edits(&project.id, &canvas, &[Edit::Add(script.clone())])
        .unwrap();
    let run = api.run_node(&project.id, &canvas, &script.id).unwrap();
    let run = wait(&api, &project.id, run);
    assert_eq!(run.status, "completed", "script: {run:?}");
    let canvas = api.canvas(&project.id, &canvas_id).unwrap();
    let written = canvas.nodes.iter().find(|n| n.id == script.id).unwrap();
    let shots = written.data["scriptShots"].as_array().unwrap();
    assert_eq!(shots[0]["title"], "Dawn");
    let (changes, linked) = rustyvision::edits::shot_nodes(written, shots);
    assert_eq!((changes.len(), linked.len()), (3, 1));
    api.save_edits(&project.id, &canvas, &changes).unwrap();

    // In-window playback reads the generated clip as raw frames.
    let path = project.root_dir.join(&clip.relative_path);
    let mut stream = rustyvision::video::Stream::open(&path, false).unwrap();
    let mut frames = 0;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        match stream.poll() {
            rustyvision::video::Next::Frame(data) => {
                assert_eq!(data.len(), 960 * 540 * 4);
                frames += 1;
            }
            rustyvision::video::Next::Ended => break,
            rustyvision::video::Next::Waiting => {
                assert!(std::time::Instant::now() < deadline, "the clip never ended");
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }
    assert!(frames > 0);

    // A folder with a SKILL.md becomes one of the user's skills.
    let folder = home.join("my-skill");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("SKILL.md"),
        "---\nname: my-skill\ndescription: A test skill.\n---\n\n# Mine\n",
    )
    .unwrap();
    api.import_skill(&folder).unwrap();
    assert!(api.skills().unwrap().iter().any(|s| s.id == "my-skill"));

    // Voice input: a WAV goes to the provider's transcription model.
    let spoken = home.join("spoken.wav");
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v", "error", "-y", "-f", "lavfi", "-i", "sine=d=1", "-ar", "16000",
        ])
        .arg(&spoken)
        .status()
        .unwrap();
    assert!(made.success());
    assert_eq!(api.transcribe(&spoken).unwrap(), "Make the fox run");

    // Drama adaptation: break a story down, draft it and build its canvas.
    let fields = [
        ("aspectRatio", "9:16".to_owned()),
        ("storyText", "A fox finds a letter in the snow.".to_owned()),
    ];
    let analysis = api.adapt_analyze(&fields, None).unwrap();
    assert_eq!(analysis["logline"], "A fox finds a letter.");
    let request =
        json!({ "analysisId": analysis["id"], "suggestionId": "sug_1", "videoModel": "sora-2" });
    let draft = api.adapt_draft(&request).unwrap();
    assert_eq!(draft["shots"][0]["dialogue"], "Who sent this?", "{draft}");
    let build = json!({
        "analysisId": analysis["id"], "runId": draft["runId"], "draft": draft,
        "imageModel": "gpt-image-1", "videoModel": "sora-2", "audioModel": "tts-1",
    });
    let workflow = api.adapt_build(&build).unwrap();
    let built = workflow["projectId"].as_str().unwrap();
    let built_canvas = api
        .canvas(built, workflow["canvasId"].as_str().unwrap())
        .unwrap();
    assert!(built_canvas.nodes.len() > 2, "{workflow}");
    assert_eq!(api.adapt_sessions().unwrap().len(), 1);

    // The agent must ask before it runs a node.
    let image = canvas.nodes.iter().find(|n| n.kind == "image").unwrap();
    let images = |seen: &Seen| {
        let seen = seen.lock().unwrap();
        seen.iter().filter(|line| line.contains("/images/")).count()
    };
    for allow in [false, true] {
        let before = images(&seen);
        let session = api.create_session(&project.id, &canvas_id).unwrap();
        let ask = format!("Please run-node:{}.", image.id);
        let ask = Turn {
            content: ask,
            ..Turn::default()
        };
        api.send_message(&project.id, &session.id, &canvas_id, &ask)
            .unwrap();
        let read = || api.session(&project.id, &session.id).unwrap();
        let mut latest = read();
        for _ in 0..120 {
            if latest.approvals.as_ref().is_some_and(|a| !a.is_empty()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
            latest = read();
        }
        let approval = latest
            .approvals
            .as_ref()
            .and_then(|a| a.first())
            .unwrap_or_else(|| panic!("no approval: {} {:?}", latest.state, latest.messages));
        println!("approval: {} | {}", approval.title, approval.detail);
        assert_eq!(images(&seen), before, "ran before being allowed");
        api.answer_approval(&project.id, &session.id, &approval.id, allow)
            .unwrap();
        for _ in 0..120 {
            latest = read();
            if !latest.busy() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        assert!(!latest.busy(), "still {}", latest.state);
        assert_eq!(
            images(&seen) > before,
            allow,
            "allow={allow} {:?}",
            latest.messages
        );
    }

    drop(server);
    std::thread::sleep(Duration::from_secs(2));
    let _ = std::fs::remove_dir_all(&home);
}

//! Drives the real server, started the way the app starts it, in a temporary
//! home. Needs Node and the repository's `node_modules`. No provider is called.

use std::time::Duration;

use rustyvision::{
    api::Api,
    edits::{Edit, new_node},
    model::Position,
    sidecar::{self, DataDirs},
    story::{Play, Waiting},
};
use serde_json::json;

#[test]
fn the_screens_requests_work_against_the_real_server() {
    let home = std::env::temp_dir().join(format!("rustyvision-test-{}", std::process::id()));
    let dirs = DataDirs::under(&home);
    let (server, api) = sidecar::start_without_env_keys(&dirs).unwrap();

    let project = api.create_project("Test").unwrap();
    assert!(project.root_dir.starts_with(&dirs.projects));
    assert_eq!(api.projects().unwrap().len(), 1);
    let canvas_id = project.active_canvas_id.clone().unwrap();
    let stale = api.canvas(&project.id, &canvas_id).unwrap();

    let text = new_node("text", Position { x: 0., y: 0. });
    let image = new_node("image", Position { x: 400., y: 0. });
    let saved = api
        .save_edits(
            &project.id,
            &stale,
            &[Edit::Add(text.clone()), Edit::Add(image.clone())],
        )
        .unwrap();
    assert_eq!(saved.nodes.len(), 2);

    // A save from an outdated copy is replayed on the newer one.
    let merged = api
        .save_edits(
            &project.id,
            &stale,
            &[Edit::Set(image.id.clone(), "prompt", json!("a fox"))],
        )
        .unwrap();
    assert_eq!(merged.nodes.len(), 2);
    assert_eq!(merged.nodes[1].text("prompt"), "a fox");

    // With no API key, a run must end in an error, not hang or succeed.
    let outcome = api
        .run_node(&project.id, &merged, &image.id)
        .and_then(|job| {
            let mut job = job;
            for _ in 0..60 {
                if job.finished() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
                job = api.job(&project.id, &job.id)?;
            }
            Ok(job)
        });
    match outcome {
        Ok(job) => assert_eq!(job.status, "error", "{job:?}"),
        Err(error) => println!("run refused: {error}"),
    }

    let file = home.join("dot.png");
    std::fs::write(&file, [0x89, b'P', b'N', b'G', 13, 10, 26, 10]).unwrap();
    let asset = api.upload_asset(&project.id, &file).unwrap();
    assert_eq!(asset.kind, "image");
    assert!(asset.path(&project.root_dir).is_file());
    assert_eq!(api.assets(&project.id).unwrap().len(), 1);

    let providers = api.providers().unwrap();
    assert!(
        providers.iter().all(|p| !p.has_api_key),
        "a key leaked in from the environment"
    );
    assert!(providers.iter().all(|p| p.kind != "opendesign-account"));
    api.save_provider("fal", "test-key-not-real", "").unwrap();
    assert!(
        api.providers()
            .unwrap()
            .iter()
            .any(|p| p.id == "fal" && p.enabled && p.has_api_key)
    );
    // A saved key makes that provider's models selectable. An empty list would
    // leave nothing to generate with.
    api.save_provider("atlascloud", "test-key-not-real", "")
        .unwrap();
    let models = api.models().unwrap();
    for kind in ["text", "image", "video"] {
        assert!(
            models
                .iter()
                .any(|m| m.provider_id == "atlascloud" && m.modality == kind),
            "no {kind} model"
        );
    }
    assert!(
        models
            .iter()
            .all(|m| m.provider_kind != "opendesign-account" && m.available != Some(false))
    );

    // Keys are sealed for the Windows account, never written as typed.
    let config = std::fs::read_to_string(dirs.root.join("config.json")).unwrap();
    assert!(!config.contains("test-key-not-real"), "{config}");

    // Model options come from the original's rules.
    let video = models
        .iter()
        .find(|m| m.provider_id == "atlascloud" && m.modality == "video")
        .unwrap();
    let specs = api.specs("video", video, "", "").unwrap();
    assert!(
        !specs.ratios.is_empty() && !specs.durations.is_empty(),
        "{specs:?}"
    );

    let folder = home.join("my-footage");
    std::fs::create_dir_all(&folder).unwrap();
    let linked = api.link_folder(&folder, "Linked").unwrap();
    assert_eq!(linked.name, "Linked");
    std::fs::write(folder.join("keep.txt"), "mine").unwrap();
    let linked = api.project(&linked.id).unwrap();
    assert!(linked.linked_external);
    api.delete_project(&linked).unwrap();
    assert!(
        folder.join("keep.txt").is_file(),
        "a connected folder lost files"
    );
    api.rename_project(&project.id, "Renamed").unwrap();
    assert_eq!(api.project(&project.id).unwrap().name, "Renamed");
    let copy = api
        .create_canvas(&project.id, "Canvas 2", Some(&canvas_id))
        .unwrap();
    assert_eq!(copy.nodes.len(), 2);
    assert_eq!(api.canvases(&project.id).unwrap().len(), 2);
    api.delete_canvas(&project.id, &copy.id).unwrap();
    assert_eq!(api.canvases(&project.id).unwrap().len(), 1);

    let zip = home.join("export.zip");
    api.export_project(&project.id, &zip).unwrap();
    assert!(zip.metadata().unwrap().len() > 100);
    api.import_project(&zip).unwrap();
    assert_eq!(api.projects().unwrap().len(), 2);
    assert!(api.all_assets().unwrap().len() >= 2);

    let templates = api.templates().unwrap();
    assert!(!templates.is_empty());
    let made = api
        .create_from_template(&templates.last().unwrap().id, "From template")
        .unwrap();
    api.delete_project(&made).unwrap();
    assert_eq!(api.projects().unwrap().len(), 2);

    assert!(!api.materials().unwrap().is_empty());
    let settings = api
        .save_settings(&json!({ "defaultAspectRatio": "1:1" }))
        .unwrap();
    assert_eq!(settings["defaultAspectRatio"], "1:1");
    api.add_provider("local", "Local", "http://127.0.0.1:9/v1")
        .unwrap();
    api.set_provider_enabled("local", false).unwrap();
    api.delete_provider("local").unwrap();
    assert!(api.providers().unwrap().iter().all(|p| p.id != "local"));

    let session = api.create_session(&project.id, &canvas_id).unwrap();
    assert!(!session.busy());
    assert_eq!(api.sessions(&project.id, &canvas_id).unwrap().len(), 1);

    // Nothing was registered in agent configs, in either home.
    for name in [".claude.json", ".claude", ".codex", ".agents"] {
        assert!(!home.join(name).exists(), "{name} written");
        assert!(
            !dirs.root.join("home").join(name).exists(),
            "private {name} written"
        );
    }
    interactive_film_plays_and_exports(&api);
    outside_agent_reaches_the_app(&dirs);

    drop(server);
    std::thread::sleep(Duration::from_secs(2));
    assert!(api.projects().is_err(), "server still running");
    let _ = std::fs::remove_dir_all(&home);
}

/// The stdio bridge an outside agent starts must reach the running server.
fn interactive_film_plays_and_exports(api: &Api) {
    let templates = api.story_templates().unwrap();
    assert!(!templates.is_empty(), "no built-in templates");
    let project = api.create_project("Interactive").unwrap();
    let body = json!({ "mode": "template", "templateId": templates[0]["id"] });
    let mut story = api.create_story(&project.id, &body).unwrap();
    assert!(story.nodes.len() > 2, "{story:?}");

    // Play to an ending, always taking the first open choice.
    let mut play = Play::start(&story);
    for _ in 0..200 {
        match play.waiting.clone() {
            Waiting::Clip => play.finish_clip(&story),
            Waiting::Choice => {
                let choices = play.choices(&story);
                let id = choices.iter().find(|c| c.1).unwrap().0.id.clone();
                play.choose(&story, &id);
            }
            Waiting::Qte(_) => play.answer_qte(&story, true),
            Waiting::Ended => break,
        }
    }
    assert_eq!(play.waiting, Waiting::Ended, "{play:?}");

    let page = api.export_story(&story, "html").unwrap();
    assert!(page.starts_with(b"<"), "not a web page");
    // Edits survive a save.
    let added = story.add_node();
    let saved = api.save_story(&story).unwrap();
    assert!(saved.node(&added).is_some());
    let report = api.validate_story(&saved).unwrap();
    assert!(report["issues"].is_array(), "{report}");
    // A scene that leads nowhere blocks the export.
    let blocked = api.export_story(&saved, "html").unwrap_err();
    assert!(blocked.to_string().contains("Check reports"), "{blocked:#}");
    assert_eq!(api.stories().unwrap().len(), 1);
    api.delete_story(&project.id, &saved.id).unwrap();
    assert!(api.stories().unwrap().is_empty());
    api.delete_project(&project).unwrap();
}

fn outside_agent_reaches_the_app(dirs: &DataDirs) {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::process::{Command, Stdio};

    let mut bridge = Command::new("node")
        .arg("--experimental-strip-types")
        .arg(rustyvision::connect::bridge_script())
        .arg(dirs.connection())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = bridge.stdin.take().unwrap();
    let mut lines = BufReader::new(bridge.stdout.take().unwrap()).lines();
    let mut ask = |message: &str| {
        writeln!(stdin, "{message}").unwrap();
        lines.next().unwrap().unwrap()
    };
    let hello = ask(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
    );
    assert!(hello.contains("serverInfo"), "{hello}");
    let tools = ask(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    assert!(tools.contains("opentv_run_node"), "{tools}");
    bridge.kill().unwrap();
    bridge.wait().unwrap();
}

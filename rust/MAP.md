# RustyVision port map

Goal: a Windows-only GPUI app that replaces the OpenTV Electron client, then a Rust server that replaces the Node one. Decisions: [DECISIONS.md](DECISIONS.md) (ADR-001 to 007). Terms: [GLOSSARY.md](GLOSSARY.md). Skill to load for porting: `rust-anything` (whole-app).

## Stage 1: GPUI app on the Node server

| Screen | Done |
|---|---|
| Home | new canvas, start from local files, recent projects, agent prompt with ideas, featured templates |
| Projects | cards with cover, type filters, search, new, connect a folder (disconnecting keeps its files), open, rename, delete, export, import |
| Skills | covers, categories, search, on/off, import a skill folder, start a project from a skill |
| Templates | gallery, new project from a template (the price benchmark one is hidden) |
| Assets | all projects, kind filters, search, import, open, show in folder |
| Canvas | add, move, connect (click or drag), select several (Ctrl or Shift click, Shift drag, Ctrl+A) and move, run, copy or delete them, arrange, duplicate, delete, undo, redo, first-and-last-frame connections, shortcuts on empty nodes, video posters, export project, zoom, fit, node list, asset library, several canvases, generate, run all or selected after a review that flags unsupported settings, stop, take switching, export film |
| Node panel | style presets, reference upload, `@` mentions of nodes and library files, prompt, model, mode, aspect ratio, resolution, duration, variations, sound, voice |
| Agent panel | chats, send, stop, allow or deny actions, asks or runs freely, model and skill choice, attachments, Markdown replies |
| Storyboard | a script node's shots: edit, reorder, add, delete, create their picture and clip nodes, extract characters; all media on the canvas |
| Video editor | drag to move and trim with optional snapping, media bin, frame preview, three clip tracks and subtitles, split, duplicate, delete, close gaps, trim, speed, colour, transitions, track mute, waveforms, SRT import and export, sound and subtitle export switches, undo, export. Export ducks music under a voiceover, fades it out and levels loudness. Beat marks on music with edge snapping. A check of the exported film: contact sheet, black and still stretches, loudness and peaks |
| 3D director | mannequins with poses, ten prop shapes, move, rotate and scale drags, a set built from a sentence, three lighting presets, grid, thirds and snap, fixed views, names, director and camera views, capture a frame or record a camera move. Software renderer, scene saved in the original's shape |
| Interactive film | templates, blank, script and canvas import, story map, scene inspector, variables, choice conditions and effects, timed events, image and video generation, preview clips, check, player with hotspots, walking, prop dragging, countdowns and quick prompts, video and sound in the window, HTML and ZIP export |
| Drama adaptation | story, video upload or link; breakdown, script draft with editable shots, canvas build; past breakdowns |
| Voice input | push to talk in the agent composer: FFmpeg records, your transcription provider writes it out |
| Connect apps | finds Claude Code, Claude Desktop, Codex, Cursor, VS Code, Antigravity, OpenCode and Hermes on this PC; installs or uninstalls RustyVision in each, with its skills, over a local MCP bridge; settings to copy for other apps |
| Plugins | built-in skill cards, way to import projects |
| Settings | provider keys (encrypted with Windows DPAPI), test, on/off, custom providers, declaring a model's type, default ratio, resolution and models, data folders, language, light, dark or system appearance, steer or queue a working agent, wheel zooms or pans the canvas |
| Language and artwork | Vietnamese and English (`desktop/lang.txt`), following Windows unless chosen; the original's covers and banner stills on the hub pages and cards |

Checked against the real server: the tests generate image, text, video and audio with a stand-in provider, export a film and an editor timeline, play an interactive template to an ending and export it, run a drama adaptation to a built canvas, transcribe a WAV, run a script node and create its shot nodes, read a clip as frames, and connect an outside MCP client. The screens were also opened in the window.

### Gaps
- No real provider has generated or transcribed anything, and the microphone was never recorded.
- Not clicked through in the window: keyboard shortcuts, Ctrl and Shift selection, the file dialogs, a full adaptation. Sound was not listened to.
- Runs only from a source checkout: needs Node, `node_modules` and this repository. No installer.
- FFmpeg is taken from `PATH`; none is bundled.
- The system proxy is not passed to the server.
- Built-in content, such as the interactive film stories, is in Vietnamese only; some server messages are in English only.
- Text box placeholders change language after a restart.
- Outside the interactive player, video and audio open in the system player; the editor previews single frames, without sound.
- 3D director: flat shading without shadows, no drag gizmo handles (dragging the object turns or sizes it), no imported or generated models.
- Interactive film: the walking character is a plain marker, not the original's drawn figures; no story tree in the player, no debugger, no online sharing. Prop dragging and quick prompts were not tried in the window.
- `@` mentions are plain `@[name]` text, not the original's inline chips.
- No online skill catalog sync.
- Beat detection assumes one steady tempo and was tried on synthetic tracks only, not on real music.
- Settings lack the original's canvas scrollbar option.
- The run review covers Run all and Run selected, not a single node's Generate button.
- Agent replies arrive in one-second steps.
- A fal key alone lists no models (the server's catalog returns none for it).

## Stage 2: port the server (not started)

rust-anything's scan: 147 units (41 ready, 71 caution, 32 UI, 3 blocked). `shared/` is a single unit.

1. `app record --http` on the server routes the app uses (the list is `rust/desktop/src/api.rs`).
2. `app front-door` creates `rust/app`; point the launcher at it.
3. Port units wave by wave, `shared/` first.

`rust/desktop/src/ports.rs`, `story.rs` (play engine), `staging.rs` and `scene.rs` are hand ports of parts of the original, not rust-anything units. `tests/ports.json`, `tests/fixtures/play.json` and `tests/fixtures/scenes.json` hold what the original returned for them. `sidecar.mjs` adds one route, `/rustyvision/specs`, so model options come from `shared/` itself.

## Not ported
The OpenSkydive voice companion: its screen control works only on macOS, and its models belong to the removed vendor. Voice input in the composer replaces the speaking part.

## Out of scope
macOS, Linux, billing, membership, pricing, campaigns, telemetry, auto-update, the OpenDesign account.

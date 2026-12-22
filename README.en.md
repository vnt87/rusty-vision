# RustyVision

[Tiếng Việt](README.md) · **English**

An AI film studio for Windows, written in Rust with [GPUI](https://www.gpui.rs/). Build short dramas and motion comics on a canvas: script, images, video, voiceover and editing.

RustyVision is a fork of [OpenTV](https://github.com/nexu-io/opentv). A native Rust app replaces the web interface and the Electron app; OpenTV's Node server is kept.

![Home](docs/screenshots/en-home.png)

## Features

- **Canvas**: connect text, image, video and audio nodes; run one node or the whole workflow; undo; several canvases per project.
- **Agent**: describe what you want; it builds the workflow and asks before generating.
- **Storyboard and video editor**: trim, join, change speed and colour, SRT subtitles, export.
- **3D director**: place mannequins, props and lights, and capture frames as references.
- **Interactive film**: branching stories, played in the app, exported as HTML or ZIP.
- **Adaptation**: break down a story or video and build it into a canvas.
- **Connect apps**: use it with Claude Code, Codex, Cursor and other MCP tools.
- **Vietnamese** and **English** interface, following Windows or your choice in Settings.

![Canvas](docs/screenshots/en-canvas.png)

## Install

There is no installer yet; the app runs from source.

You need:

- Windows 10 or 11
- [Rust](https://rustup.rs/) and the MSVC Build Tools
- [Node.js](https://nodejs.org/) 22.19 or later
- [FFmpeg](https://ffmpeg.org/) (with `ffplay`) on `PATH`, to play and export video

```powershell
git clone https://github.com/vnt87/rusty-vision.git
cd rusty-vision
$env:OPENTV_SKIP_YTDLP_DOWNLOAD = '1'; npm ci
cd rust/desktop
cargo run --release
```

## First steps

1. Open **Settings → Model providers** and enter your API key. Keys set in environment variables, such as `GEMINI_API_KEY`, are used too.
2. On **Home**, pick a template or create a new canvas.
3. Choose a model on each node and run it.

Generating calls the provider you choose and may be charged to your account.

Data is kept in `%USERPROFILE%\.rustyvision` and `%USERPROFILE%\RustyVisionProjects`.

## Current limits

- Windows only.
- Not yet tried against a real provider; the tests use a stand-in.
- Some built-in content, such as the interactive film stories, is in Vietnamese only. Some server messages are in English only.

The full list is in [rust/MAP.md](rust/MAP.md).

## Development

```powershell
npm run typecheck          # server
cd rust/desktop
cargo test                 # starts the real server against a stand-in provider
cargo clippy --all-targets -- -D warnings
```

Interface strings are in `rust/desktop/lang.txt`, one `English|Tiếng Việt` row each. See [rust/desktop/README.md](rust/desktop/README.md) and [rust/DECISIONS.md](rust/DECISIONS.md).

## License

[Apache-2.0](LICENSE). RustyVision is based on OpenTV by the OpenTV Contributors (OpenDesign); see [NOTICE](NOTICE).

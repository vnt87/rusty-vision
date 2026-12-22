# RustyVision desktop

Windows client in GPUI. It starts this repository's server as a child process. Status and known gaps: [../MAP.md](../MAP.md).

## Run
Needs Rust, the MSVC build tools, Node 22.19 or later, and the server's dependencies.

```powershell
$env:OPENTV_SKIP_YTDLP_DOWNLOAD = '1'; npm ci   # in the repository root
cargo run                                       # in rust/desktop
cargo build --release                           # target/release/rustyvision.exe, no console window
```

Add an API key under Settings, then pick a model on a node. Keys set in environment variables, such as `GEMINI_API_KEY`, are used too. Generating calls the provider and may cost money.

Video posters and playback, film export, the video editor, camera recordings and voice input need FFmpeg on `PATH`, as does `cargo test`. Sound in the interactive player also needs `ffplay`, which comes with FFmpeg.

Voice input uses the first enabled OpenAI-compatible provider that lists a transcription model. The recording is sent to it.

Drama adaptation uses your default text model.

Canvas keys: Ctrl+Z undo, Ctrl+Y redo, Ctrl+D duplicate, Ctrl+A select all, Delete remove. Ctrl or Shift click adds a node to the selection; Shift drag selects a box.

| Variable | Effect |
|---|---|
| `RUSTYVISION_HOME` | Folder to use instead of `%USERPROFILE%` for data |
| `RUSTYVISION_NODE` | Node executable to use |

## Check
```powershell
cargo test                                     # starts the real server with no environment keys, against a local stand-in provider
cargo clippy --all-targets -- -D warnings
```

The interface is in Vietnamese and English. It follows the Windows language (Vietnamese, otherwise English); change it under Settings → Defaults. Strings are in `lang.txt`, one `English|Tiếng Việt` row each.

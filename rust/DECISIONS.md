# Decisions

## ADR-001: Scope of the first version
Status: accepted (2026-12-22)
Context: the original is about 113k lines of React UI and 88k lines of server.
Decision: projects, node canvas, image and video generation, asset library and settings first. Voice, 3D director, video editor, interactive drama, remake, agent panel and MCP come later.
Consequences: canvases made with those features are not editable in RustyVision.

## ADR-002: Windows only, native UI in GPUI
Status: accepted (2026-12-22)
Context: the user wants a Windows desktop client and prefers GPUI.
Decision: `rust/desktop` uses GPUI through `gpui-kit`. No web view, no Electron, no macOS or Linux work.
Consequences: every screen is written by hand; rust-anything does not port UI.

## ADR-003: GPUI first on the Node server, then port the server
Status: accepted (2026-12-22)
Context: a usable app is wanted before the server is ported.
Decision: the app starts the original server as a child process (`rust/desktop/sidecar.mjs`). The server is later ported with rust-anything behind a Rust front door in `rust/app`.
Consequences: Node is required until the lift. Paths under `server/` and `shared/` stay as they are.

## ADR-004: No vendor cloud and nothing to buy
Status: accepted (2026-12-22)
Context: the user wants no purchase references or ads.
Decision: the OpenDesign account provider and its models are hidden; billing, recharge, membership, pricing, campaigns and vendor links are not ported. Prices and provider promo notes are not shown. Third-party providers stay, with the user's own keys.
Consequences: the server still contains that code until each part is ported or dropped. `LICENSE` and the attributions in `NOTICE` stay (Apache-2.0).

## ADR-005: No telemetry, crash reporting or vendor auto-update
Status: accepted (2026-12-22)
Decision: the server runs with `OPENTV_TELEMETRY=0`, `DO_NOT_TRACK=1` and `OPENTV_PRISM_ENV=off`. The app has no updater.
Consequences: updates are manual.

## ADR-006: Own data folders, no import
Status: accepted (2026-12-22)
Context: the server writes to `~/.opentv` in several places, and its normal entry point registers itself in agent configs under the home folder.
Decision: settings and keys in `%USERPROFILE%\.rustyvision`, projects in `%USERPROFILE%\RustyVisionProjects`. The server's `HOME` is `.rustyvision\home`, and the launcher calls `createServer` with `writeRuntimeState: false`.
Consequences: OpenTV projects are not visible. Local agent CLIs cannot find their configs from the server, which matters when the agent panel is added.

## ADR-007: Agent panel and templates join the first version
Status: accepted (2026-12-22); amends ADR-001
Context: the user then asked for reasonable feature and visual parity with the original.
Decision: add the agent panel, templates and the canvas features listed in [MAP.md](MAP.md). The agent runs with `permissionMode: on-request`, so it asks before acting. Provider keys are sealed with Windows DPAPI through the server's desktop secret bridge.
Consequences: the stand-in for the bridge's IPC channel lives in `rust/desktop/sidecar.mjs`.

## ADR-008: The "later" features join the parity target
Status: accepted (2026-12-22); amends ADR-001 and ADR-007
Context: the user then set the goal of reasonable feature and visual parity with the original.
Decision: build the video editor, 3D director, interactive film, drama adaptation, voice input, plugins and app connections. The OpenSkydive voice companion is not ported (screen control is macOS only; its models are the vendor's). The 3D director uses its own small renderer instead of a 3D engine.
Consequences: each is smaller than the original's; the differences are listed in [MAP.md](MAP.md).

## ADR-009: Adaptations are written by the user's text model
Status: accepted (2026-12-22)
Context: the server writes drama adaptations with the vendor account only, which ADR-004 removes.
Decision: `rust/desktop/sidecar.mjs` replaces `ProviderService.generateAdaptationText` with `generateText`, so the user's default text model is used. The original server code is unchanged.
Consequences: quality depends on that model; the prompts were tuned for other models. The override must move into the Rust server when it is ported.

## ADR-010: Vietnamese and English only, and no upstream web or Electron app
Status: accepted (2026-12-22)
Context: this fork serves Vietnamese and English users and ships only the Rust client.
Decision: remove the React web UI, the Electron app, their tests, docs, sample projects, the macOS voice companion and every other language. Server messages with no language switch are in English.
Consequences: merging later upstream changes is hard, and porting a removed feature means reading it in `nexu-io/opentv`.

## ADR-011: Connect apps writes agent settings on request
Status: accepted (2026-12-22); amends ADR-006
Context: the user wants installed agent apps found and connected without editing files.
Decision: `rust/desktop/apps.mjs` runs with the user's real environment and writes a `rustyvision` MCP entry and the bundled skills only when Install is pressed. It reuses the original's detection, config patching and transactions; the original installer is not used, because its launcher bypasses the running app. Entries and skill files that RustyVision did not write are left alone.
Consequences: OpenTV's installer treats skills installed by RustyVision as someone else's, and the other way round.

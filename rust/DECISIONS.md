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

## ADR-012: Sign in to Magnific instead of pasting a key
Status: accepted (2026-12-22)
Context: users want to spend the credits they already have. Tested on 2026-12-22: `mcp.magnific.com` lets a desktop app register itself and sign in with a loopback redirect and PKCE; one image on Auto cost 80 credits.
Decision: a `mcp-account` provider calls Magnific's hosted MCP server. Tokens are sealed like API keys, so only the desktop app can sign in. A generation is submitted once and never retried, and a video job id is saved before waiting. Models Magnific marks as recommended are listed unless "Show all models" is on. Image and video only for now.
Consequences: the model lists and tool shapes are Magnific's to change. ElevenLabs follows in ADR-015.

## ADR-013: Sign in with ChatGPT for text
Status: accepted (2026-12-22)
Context: users want their ChatGPT plan without installing Codex. Tested on 2026-12-22: the open-source preview granted `chatgpt.tokens.use.direct` to a self-registered loopback app, and one Responses request succeeded.
Decision: a `chatgpt-plan` provider calls `/v1/responses` with `store: false` and `stream: true`. The issued client id is kept through sign-out; tokens are sealed and revoked on sign-out. A failed request is not retried or moved to another paid route. The ID token's signature is not checked: it comes straight from the token endpoint over TLS.
The built-in agent uses the same sign-in through the Responses API: each request gets a current token and is reshaped at the transport boundary (system text to `instructions`, no sampling or length fields), and consent is bound to the account rather than the token. An agent request that names no model uses the plan only when no other provider can serve it.
Consequences: text only. An agent turn makes many requests, so it spends the plan faster than text nodes. It is a preview that OpenAI can change or close, and its eligibility rules are not published.

## ADR-014: ChatGPT images through Codex CLI
Status: accepted (2026-12-22)
Context: users want image generation on their ChatGPT plan. Sign in with ChatGPT lists image generation as unsupported. Tested on 2026-12-22: `codex exec` with `$imagegen` made an image and saved it under `$CODEX_HOME/generated_images/<thread id>`.
Decision: a `codex-cli` provider, off until the user turns it on, offers one image model when Codex is signed in with ChatGPT. Codex runs read-only, in an empty folder, without the user's config or rules. It serves an image that names no model unless the user saved another default, and new image nodes take it. A failure is not retried or moved to a paid provider.
Consequences: size and aspect ratio are only requests in the prompt. It depends on Codex's output folder layout, which is not a documented interface.

## ADR-015: Sign in to ElevenLabs
Status: accepted (2026-12-22); not yet tried against the real sign-in
Context: ElevenLabs has a hosted MCP server but no client registration. A client is identified by the address of a description it publishes.
Decision: `docs/oauth/client.json` is served by GitHub Pages and names a fixed loopback port, 53682. Only the scopes needed to read usage and generate are requested. The sign-in code shared with Magnific is in `server/providers/mcp-base.ts`.
Consequences: sign-in fails until the file is published, or while the port is taken. Moving the file means changing `CLIENT_URL` and signing in again. Video is built from the tool descriptions only, since the account used for development has no video access.

## ADR-016: Finishing and review practice from Cinetic
Status: accepted (2026-12-22)
Context: [Cinetic](https://github.com/Leonxlnx/cinetic) (MIT) teaches coding agents to make launch films in code. Films here are made from generated clips, so its renderers fit poorly, but export finishing and review were missing.
Decision: export ducks music under a voiceover, fades it out and levels the film to -14 LUFS, on by default with a switch in the editor. An FFmpeg-only check reports on an exported film. A `film-direction` skill is written in our own words. The editor marks beats and snaps to them. Not taken: the Remotion kit (React and Chromium, and Remotion's license is paid for larger companies, against ADR-004), the Python tools (a new runtime), the sound catalog (recordings under their own terms) and the brand logos (trademarks).
Consequences: exports sound different from the original's; the levelling adds two FFmpeg passes over the sound. The credit is in `NOTICE`.

## ADR-016: The agent panel's model menu, and Claude Code turns
Status: accepted (2026-12-22); no Claude Code turn has been run for real
Context: the menu listed every text model the server knew, including providers reached only through an environment variable. The server could already run a turn through Claude Code, which the client never asked for.
Decision: sign-ins come first, then API keys. A key found only in the environment is left out while anything else is available. Claude Code appears when installed; its turns get no built-in tools and no user settings, only the canvas tools, and only the read ones unless the composer says "Runs without asking". It has no per-action approval, so asking cannot be offered.
Consequences: Claude turns spend the user's Claude plan. Changing engine keeps the chat, with a summary of earlier turns.

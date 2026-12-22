# AGENTS.md

RustyVision is a Windows client for OpenTV, written in Rust with GPUI. It is a fork of `nexu-io/opentv`.

## Layout

- `rust/desktop/`: the client. It starts the Node server through `rust/desktop/sidecar.mjs`.
- `server/`, `shared/`: the original OpenTV server (Hono, TypeScript run with `--experimental-strip-types`; keep it `erasableSyntaxOnly`).
- `mcp/`, `cli/`, `skills/`, `templates/`, `scripts/local-h3/`: agent access and content the server uses.
- `rust/MAP.md`, `rust/DECISIONS.md`: what is ported and why.

## Languages

The only languages are Vietnamese and English. Interface text goes in `rust/desktop/lang.txt` as `English|Tiếng Việt`. Do not add Chinese text.

## Checks

```bash
npm run typecheck
cd rust/desktop && cargo test && cargo clippy --all-targets -- -D warnings
```

Tests use stand-in providers and a temporary home folder. Never call paid services or write to the real home folder from a test.

## Identifiers

Do not rename the `opendesign-tv://` protocol, `.opendesign-tv.zip` exports, data folders or keychain service names: existing projects depend on them.

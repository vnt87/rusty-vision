// Lets an outside agent use the running RustyVision over MCP. The agent starts
// this as a stdio server; it forwards to the app's own server, so provider keys
// stay sealed inside the app.
import { readFileSync } from 'node:fs';
import { startTurnBridge } from '../../mcp/turn-bridge.ts';

let connection;
try {
  connection = JSON.parse(readFileSync(process.argv[2], 'utf8'));
} catch (error) {
  process.stderr.write(`Open RustyVision, then reconnect this client. (${error.code ?? error.message})\n`);
  process.exit(1);
}
await startTurnBridge(new URL(connection.url), { token: connection.token });

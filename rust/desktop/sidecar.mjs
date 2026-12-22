// Starts the original server for RustyVision and hands the app its session token.
// Uses createServer directly: the normal entry point registers itself in the
// user's agent configs (writeRuntimeState), which RustyVision must not do.
import { rmSync } from 'node:fs';
import { createInterface } from 'node:readline';

// Provider keys are sealed by the app (Windows DPAPI). The server speaks to its
// sealer over Node IPC (the app sets OPENTV_SAFE_STORAGE), so stand in for the
// channel with stdin and stdout.
process.connected = true;
process.send = (message, callback) => {
  if (message?.type === 'opentv:secret') {
    process.stdout.write(`rustyvision:secret ${JSON.stringify(message)}\n`);
  }
  callback?.(null);
  return true;
};

const { createServer } = await import('../../server/index.ts');
const { getAllowedAspectRatios, getAllowedDurations, getAllowedResolutions } =
  await import('../../shared/model-capabilities.ts');

// The original writes adaptations with its own cloud account only. RustyVision
// has no such account, so those requests go to the user's text model.
const { ProviderService } = await import('../../server/providers/store.ts');
ProviderService.prototype.generateAdaptationText = function ({ messages, temperature, maxTokens, signal }) {
  return this.generateText({ messages, temperature, maxTokens, signal });
};

const handle = await createServer({ writeRuntimeState: false });

// One extra route: the options a model offers, from the original's own rules.
const listeners = handle.server.listeners('request');
const serve = (request, response) => {
  for (const listener of listeners) listener.call(handle.server, request, response);
};
handle.server.removeAllListeners('request');
handle.server.on('request', (request, response) => {
  if (request.url !== '/rustyvision/specs') return serve(request, response);
  if (request.headers['x-opentv-token'] !== handle.apiToken) return response.writeHead(401).end();
  let body = '';
  request.on('data', chunk => { body += chunk; });
  request.on('end', () => {
    try {
      const { kind, model, mode, ratio } = JSON.parse(body);
      response.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({
        ratios: getAllowedAspectRatios(kind, model, mode),
        resolutions: kind === 'audio' || kind === 'text' ? [] : getAllowedResolutions(kind, model, ratio, mode),
        durations: kind === 'video' ? getAllowedDurations(model) : [],
      }));
    } catch (error) {
      response.writeHead(400, { 'content-type': 'application/json' }).end(JSON.stringify({ error: String(error) }));
    }
  });
});

await handle.listen(0, '127.0.0.1');
// Written by the app once the server is up (see mcp-bridge.mjs); removed here.
const connection = process.argv[2];
process.stdout.write(`rustyvision:ready ${JSON.stringify({ url: handle.url, token: handle.apiToken })}\n`);

// The app holds stdin open. End of input means it exited, however it exited.
let closing = false;
const close = async () => {
  if (closing) return;
  closing = true;
  setTimeout(() => process.exit(0), 4000).unref();
  if (connection) rmSync(connection, { force: true });
  await handle.close().catch(error => console.error(error));
  process.exit(0);
};
createInterface({ input: process.stdin })
  .on('line', line => process.emit('message', JSON.parse(line)))
  .on('close', close);

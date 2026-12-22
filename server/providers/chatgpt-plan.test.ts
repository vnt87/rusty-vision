// A stand-in OpenAI on 127.0.0.1: sign-in, models and streamed replies.
import assert from 'node:assert/strict';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { after, before, beforeEach, test } from 'node:test';

const home = await mkdtemp(path.join(tmpdir(), 'rv-chatgpt-'));
process.env.HOME = home;
process.env.USERPROFILE = home;
const configPath = path.join(home, '.opentv', 'config.json');
process.env.OPENTV_CONFIG_PATH = configPath;

const { ProviderService } = await import('./store.ts');
const { responsesInput, setChatGptServerForTests } = await import('./chatgpt-plan.ts');
const { runPiTurn } = await import('../agents/pi-embedded.ts');
const { setCodexForTests } = await import('./codex-image.ts');

const box = async (operation: 'seal' | 'open', data: string) => operation === 'seal'
  ? Buffer.from(data).reverse().toString('base64')
  : Buffer.from(data, 'base64').reverse().toString('utf8');

let base = '';
let nonce = '';
let lifetime = 3600;
let scope = '';
let tokenRequests: URLSearchParams[] = [];
let revoked: URLSearchParams[] = [];
let sent: any[] = [];
let reply: object[] = [];
let replies: object[][] = [];
let sentKeys: string[] = [];

const server = createServer(async (request, response) => {
  const chunks: Buffer[] = [];
  for await (const chunk of request) chunks.push(chunk);
  const body = Buffer.concat(chunks).toString('utf8');
  const json = (value: unknown, status = 200) =>
    response.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(value));
  if (request.url === '/api/accounts/oauth/token') {
    tokenRequests.push(new URLSearchParams(body));
    const n = tokenRequests.length;
    const claims = { iss: base, aud: 'oaiapp_1', nonce, sub: 'user-1', exp: Date.now() / 1000 + 600 };
    return json({
      access_token: `access-${n}`, refresh_token: `refresh-${n}`, expires_in: lifetime, scope,
      id_token: `x.${Buffer.from(JSON.stringify(claims)).toString('base64url')}.y`,
    });
  }
  if (request.url === '/.well-known/openid-configuration') return json({ revocation_endpoint: `${base}/revoke` });
  if (request.url === '/revoke') {
    revoked.push(new URLSearchParams(body));
    return json({});
  }
  if (request.url === '/v1/models') {
    return json({ models: [
      { slug: 'gpt-a', display_name: 'GPT A', visibility: 'list' },
      { slug: 'secret', visibility: 'hide' },
    ] });
  }
  if (request.url === '/v1/responses') {
    sent.push(JSON.parse(body));
    sentKeys.push(request.headers.authorization!);
    response.writeHead(200, { 'content-type': 'text/event-stream' });
    return response.end((replies.shift() ?? reply).map(event => `data: ${JSON.stringify(event)}\n\n`).join(''));
  }
  response.writeHead(404).end();
});

before(async () => {
  await new Promise<void>(ready => server.listen(0, '127.0.0.1', ready));
  const address = server.address();
  base = `http://127.0.0.1:${typeof address === 'object' && address ? address.port : 0}`;
  setChatGptServerForTests(base);
});
after(async () => {
  server.closeAllConnections();
  server.close();
  await rm(home, { recursive: true, force: true });
});
beforeEach(async () => {
  scope = 'openid chatgpt.tokens.use.direct';
  lifetime = 3600;
  tokenRequests = [];
  revoked = [];
  sent = [];
  replies = [];
  sentKeys = [];
  reply = [{ type: 'response.output_text.delta', delta: 'OK' }, { type: 'response.completed' }];
  await rm(path.dirname(configPath), { recursive: true, force: true });
});

const service = () => new ProviderService(configPath, box);

/** Starts a sign-in, plays the browser and waits for the outcome. */
async function signIn(providers: InstanceType<typeof ProviderService>) {
  const page = new URL(await providers.signIn('chatgpt'));
  nonce = page.searchParams.get('nonce')!;
  const back = new URL(page.searchParams.get('redirect_uri')!);
  assert.equal(back.pathname, '/auth/callback');
  const first = page.searchParams.get('client_id') === 'dynamic_agent_client';
  back.search = new URLSearchParams({
    code: 'c', state: page.searchParams.get('state')!, ...(first && { client_id: 'oaiapp_1' }),
  }).toString();
  await fetch(back);
  for (let i = 0; i < 200; i++) {
    const status = await providers.account('chatgpt').status();
    if (!status.pending) return { status, page };
    await new Promise(done => setTimeout(done, 20));
  }
  throw new Error('sign-in never finished');
}

test('sign-in registers once, seals the tokens and lists visible models', async () => {
  const providers = service();
  const { status, page } = await signIn(providers);
  assert.deepEqual(status, { signedIn: true, pending: false });
  assert.match(page.searchParams.get('ext_agent_host_id')!, /^urn:uuid:/);
  assert.equal(tokenRequests[0].get('client_id'), 'oaiapp_1');
  assert.ok(!(await readFile(configPath + '.sign-in', 'utf8')).includes('refresh-1'));
  const models = await providers.listModels({ providerId: 'chatgpt' });
  assert.deepEqual(models.map(model => model.id), ['chatgpt:gpt-a']);

  await providers.signOut('chatgpt');
  assert.equal(revoked[0].get('token'), 'refresh-1');
  assert.equal(await providers.chatGptRoute(), undefined);
  const again = await signIn(providers);
  assert.equal(again.page.searchParams.get('client_id'), 'oaiapp_1');
  assert.equal(again.page.searchParams.get('agent_name_hint'), null);
  assert.equal(again.page.searchParams.get('ext_agent_host_id'), page.searchParams.get('ext_agent_host_id'));
});

test('nothing is saved without permission to use the plan', async () => {
  scope = 'openid email';
  const { status } = await signIn(service());
  assert.equal(status.signedIn, false);
  assert.match(status.error!, /plan/);
});

test('text is sent in the shape the preview accepts', async () => {
  const providers = service();
  await signIn(providers);
  const deltas: string[] = [];
  const result = await providers.generateText({
    providerId: 'chatgpt', model: 'chatgpt:gpt-a', temperature: 0.4, maxTokens: 10,
    messages: [{ role: 'system', content: 'Be short.' }, { role: 'user', content: 'Say OK.' }],
    onDelta: delta => { deltas.push(delta); },
  });
  assert.equal(result.content, 'OK');
  assert.deepEqual(deltas, ['OK']);
  assert.deepEqual(sent, [{
    model: 'gpt-a', store: false, stream: true, instructions: 'Be short.',
    input: [{ type: 'message', role: 'user', content: [{ type: 'input_text', text: 'Say OK.' }] }],
  }]);
});

test('a usage limit or a cut-off reply fails without a second request', async () => {
  const providers = service();
  await signIn(providers);
  const ask = () => providers.generateText({
    providerId: 'chatgpt', model: 'chatgpt:gpt-a', messages: [{ role: 'user', content: 'Hi' }],
  });
  reply = [{ type: 'response.failed', response: { error: { code: 'subscription_sharing_usage_limit_exceeded' } } }];
  await assert.rejects(ask(), /usage limit/);
  reply = [{ type: 'response.output_text.delta', delta: 'O' }];
  await assert.rejects(ask(), /early/);
  assert.equal(sent.length, 2);
});

test('concurrent calls refresh once', async () => {
  lifetime = 1;
  const providers = service();
  await signIn(providers);
  lifetime = 3600;
  await Promise.all([1, 2, 3].map(() => providers.account('chatgpt').listModels()));
  const refreshes = tokenRequests.filter(body => body.get('grant_type') === 'refresh_token');
  assert.equal(refreshes.length, 1);
  assert.equal(refreshes[0].get('refresh_token'), 'refresh-1');
});

test('assistant turns go back as output text and JSON is asked for in words', () => {
  const { instructions, input } = responsesInput([{ role: 'assistant', content: 'Done' }], true);
  assert.match(instructions, /JSON/);
  assert.deepEqual(input, [{ type: 'message', role: 'assistant', content: [{ type: 'output_text', text: 'Done' }] }]);
});

test('the built-in agent runs a tool call on the plan', async () => {
  // Expires at once, so every request of the turn has to take a current token.
  lifetime = 1;
  const providers = service();
  await signIn(providers);
  const call = { type: 'function_call', id: 'fc_1', call_id: 'call_1', name: 'opentv_probe', arguments: '{}' };
  const message = { type: 'message', id: 'msg_1', role: 'assistant', status: 'completed',
    content: [{ type: 'output_text', text: 'Done.', annotations: [] }] };
  const completed = { type: 'response.completed', response: { id: 'r', status: 'completed' } };
  replies = [
    [{ type: 'response.output_item.added', output_index: 0, item: { ...call, arguments: '' } },
      { type: 'response.output_item.done', output_index: 0, item: call }, completed],
    [{ type: 'response.output_item.added', output_index: 0, item: { ...message, content: [] } },
      { type: 'response.content_part.added', output_index: 0, content_index: 0,
        part: { type: 'output_text', text: '', annotations: [] } },
      { type: 'response.output_text.delta', output_index: 0, content_index: 0, delta: 'Done.' },
      { type: 'response.output_item.done', output_index: 0, item: message }, completed],
  ];
  let ran = 0;
  const routes: string[] = [];
  let final = '';
  const noop = () => {};
  const callbacks = new Proxy({}, { get: (_, name) => name === 'onMessageComplete'
    ? (_id: string, text: string) => { final = text; } : noop });
  await runPiTurn({
    authorizeText: async (route: { apiKey: string }) => { routes.push(route.apiKey); },
    session: { id: 's', messages: [] }, cwd: home, systemPrompt: 'Be short.', requested: 'chatgpt:gpt-a',
    prompt: 'Run the probe.', prior: [], callbacks,
    assistantMsg: { id: 'm', role: 'assistant', content: '', createdAt: new Date().toISOString() },
    extraTools: [{ name: 'opentv_probe', label: 'Probe', description: 'Test tool.',
      parameters: { type: 'object', properties: {} },
      execute: async () => { ran++; return { content: [{ type: 'text', text: 'probed' }] }; } }],
    deps: { providers, conversationKey: 'k' },
    context: { projectId: 'p', canvasId: 'c', mode: 'auto', signal: new AbortController().signal,
      askBeforeExecution: false },
  } as never);

  assert.equal(ran, 1);
  assert.equal(final, 'Done.');
  assert.deepEqual(routes, ['chatgpt:user-1', 'chatgpt:user-1']);
  assert.equal(sent.length, 2);
  for (const request of sent) {
    assert.equal(request.model, 'gpt-a');
    assert.equal(request.store, false);
    assert.match(request.instructions, /Be short\./);
    assert.ok(!('temperature' in request) && !('max_output_tokens' in request));
    assert.ok(request.input.every((item: any) => item.role !== 'system' && item.role !== 'developer'));
    assert.ok(request.tools.some((tool: any) => tool.name === 'opentv_probe'));
  }
  assert.ok(sent[1].input.some((item: any) => item.type === 'function_call_output'));
  assert.notEqual(sentKeys[1], sentKeys[0]);
});

/** A stand-in Codex: answers `login status` and writes an image like `exec` does. */
async function fakeCodex(login: string, makes = true) {
  const codexHome = path.join(home, 'codex-home');
  const script = path.join(home, 'codex.cjs');
  await rm(codexHome, { recursive: true, force: true });
  await writeFile(script, `
const fs = require('fs'), path = require('path');
const args = process.argv.slice(2);
if (args[0] === 'login') { console.log(${JSON.stringify(login)}); process.exit(0); }
let input = '';
process.stdin.on('data', chunk => input += chunk).on('end', () => {
  const home = ${JSON.stringify(codexHome)};
  fs.mkdirSync(path.join(home, 'generated_images', 't-1'), { recursive: true });
  fs.writeFileSync(path.join(home, 'seen.json'), JSON.stringify({ args, input }));
  console.log(JSON.stringify({ type: 'thread.started', thread_id: 't-1' }));
  if (${makes}) fs.writeFileSync(path.join(home, 'generated_images', 't-1', 'a.png'), 'PNG');
  else console.log(JSON.stringify({ type: 'turn.failed', error: { message: 'You have hit your usage limit.' } }));
});
`);
  setCodexForTests(script, codexHome);
  return async () => JSON.parse(await readFile(path.join(codexHome, 'seen.json'), 'utf8'));
}

async function withCodex() {
  const providers = service();
  await providers.upsertProvider({ id: 'codex', enabled: true });
  return providers;
}

test('an image that names no model runs through Codex, read-only', async () => {
  const seen = await fakeCodex('Logged in using ChatGPT');
  const providers = await withCodex();
  const models = await providers.listModels({ providerId: 'codex' });
  assert.deepEqual(models.map(model => [model.id, model.preferred]), [['codex:image', true]]);

  const result = await providers.generateImage({ prompt: 'An apple', aspectRatio: '16:9' });
  assert.equal(result.providerId, 'codex');
  assert.equal(result.outputs[0].buffer.toString(), 'PNG');
  const { args, input } = await seen();
  assert.deepEqual(args.slice(-4), ['-s', 'read-only', '--json', '-']);
  assert.ok(args.includes('--ignore-user-config'));
  assert.match(input, /^\$imagegen An apple\nAspect ratio: 16:9\./);
});

test('a saved default or an API-key sign-in keeps Codex out of the way', async () => {
  let seen = await fakeCodex('Logged in using an API key');
  const providers = await withCodex();
  assert.deepEqual(await providers.listModels({ providerId: 'codex' }), []);
  await assert.rejects(providers.generateImage({ prompt: 'x' }));
  await assert.rejects(seen(), { code: 'ENOENT' });

  seen = await fakeCodex('Logged in using ChatGPT');
  await providers.updateUserSettings({ defaultModels: { image: 'magnific:auto' } });
  assert.equal((await providers.listModels({ providerId: 'codex', refresh: true }))[0].preferred, false);
  await assert.rejects(providers.generateImage({ prompt: 'x' }));
  await assert.rejects(seen(), { code: 'ENOENT' });
});

test('a used-up plan says so and nothing else is tried', async () => {
  await fakeCodex('Logged in using ChatGPT', false);
  const providers = await withCodex();
  await assert.rejects(providers.generateImage({ prompt: 'x', model: 'codex:image' }), /usage limit/);
});

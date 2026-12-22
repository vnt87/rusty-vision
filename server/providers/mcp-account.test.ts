// A stand-in Magnific and ElevenLabs: sign-in pages and an MCP server on 127.0.0.1.
import assert from 'node:assert/strict';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { after, before, beforeEach, test } from 'node:test';
import type { MagnificAccount } from './mcp-account.ts';
import type { VideoOrder } from '../../shared/types.ts';

const home = await mkdtemp(path.join(tmpdir(), 'rv-mcp-'));
process.env.HOME = home;
process.env.USERPROFILE = home;
const configPath = path.join(home, '.opentv', 'config.json');
process.env.OPENTV_CONFIG_PATH = configPath;

const { ProviderService } = await import('./store.ts');
const { parseModelText, setMagnificServerForTests } = await import('./mcp-account.ts');
const { setElevenLabsServerForTests } = await import('./elevenlabs-account.ts');

const box = async (operation: 'seal' | 'open', data: string) => operation === 'seal'
  ? Buffer.from(data).reverse().toString('base64')
  : Buffer.from(data, 'base64').reverse().toString('utf8');

const png = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
const videoList = `models[2]:
  - slug: kling-25
    name: Kling 2.5
    aspectRatios[2]: "16:9","9:16"
    durations[2]: 5,10
    resolutions[1]: 720p
    agentRecommendation:
      tier: sota
  - slug: plain
    name: Plain
    durations[1]: 8`;

let base = '';
let tokenRequests: URLSearchParams[] = [];
let calls: { name: string; args: any }[] = [];
let lifetime = 3600;
let jobStatus = 'completed';

const jwt = `x.${Buffer.from(JSON.stringify({ sub: 'user-1' })).toString('base64url')}.y`;
const asText = (value: unknown) => ({ content: [{ type: 'text', text: JSON.stringify(value) }] });
const tools: Record<string, (args: any) => object> = {
  account_balance: () => ({ structuredContent: { plan: { productName: 'Premium' }, credits: { available: 100 } } }),
  images_models_list: () => ({ structuredContent: { models: [
    { slug: 'auto', name: 'Auto', supportsReferences: true, agentRecommendation: { rank: 0 } },
    { slug: 'hidden', name: 'Hidden' },
  ] } }),
  video_models_list: () => ({ content: [{ type: 'text', text: videoList }] }),
  images_generate: () => ({ structuredContent: { creations: [{ identifier: 'img1' }] } }),
  video_generate: () => ({ structuredContent: { creations: [{ identifier: 'vid1' }] } }),
  creations_wait: args => ({ structuredContent: {
    allTerminal: jobStatus !== 'processing',
    results: [{ identifier: args.creationIdentifiers[0], status: jobStatus, results: { url: `${base}/file` } }],
  } }),
  creations_request_upload: () => ({ structuredContent: { proxyUploadUrl: `${base}/upload`, path: 'tmp/1' } }),
  creations_finalize_upload: () => ({ structuredContent: { identifier: 'ref1' } }),
  // ElevenLabs answers in JSON text.
  account_get_usage: () => asText({ tier: 'free', character_count: 40, character_limit: 100 }),
  creative_get_flow_node_types: () => asText({ node_types: [
    { type: 'image-generation', default_model_id: 'gpt-image-2', available_models: [
      { id: 'gpt-image-2', name: 'GPT Image 2' }, { id: 'krea-3', name: 'Krea 3' },
      { id: 'topaz-image-upscale-v2', name: 'Upscale' },
    ] },
    { type: 'video-generation', available_models: [] },
    { type: 'tts', default_model_id: 'eleven_v4', available_models: [{ id: 'eleven_v4', name: 'v4' }] },
    { type: 'music', default_model_id: 'eleven_music_v2_5', available_models: [{ id: 'eleven_music_v2_5', name: 'Music' }] },
    { type: 'llm', available_models: [{ id: 'some-llm', name: 'LLM' }] },
  ] }),
  creative_list_voices: () => asText({ voices: [
    { voice_id: 'clone', name: 'Mine', category: 'cloned' }, { voice_id: 'bella', name: 'Bella', category: 'premade' },
  ] }),
  creative_get_model_schema: () => asText({ parameters: [
    { name: 'aspect_ratio', options: [{ value: '1:1' }, { value: '16:9' }] },
    { name: 'resolution', options: [{ value: '1K' }] },
  ] }),
  creative_create_flow: () => asText({ flow_id: 'flow1' }),
  creative_create_asset_upload: () => asText({ upload_url: `${base}/upload`, asset_id: 'asset1' }),
  creative_finalize_asset_upload: () => asText({ node_id: 'node1', status: 'ready' }),
  creative_generate_image: () => asText({ flow_id: 'flow1', session_ids: ['s1'] }),
  creative_generate_speech: () => asText({ flow_id: 'flow2', session_ids: ['s2'] }),
  creative_generate_in_flow: () => asText({ flow_id: 'flow3', session_id: 's3' }),
  creative_get_flow_run_status: () => asText(jobStatus === 'completed'
    ? { all_completed: true, generations: [{ status: 'completed', content_url: `${base}/file` }] }
    : { all_completed: true, has_failures: true, generations: [{ status: 'failed', error: 'blocked by moderation' }] }),
};

const server = createServer(async (request, response) => {
  const chunks: Buffer[] = [];
  for await (const chunk of request) chunks.push(chunk);
  const body = Buffer.concat(chunks).toString('utf8');
  const url = new URL(request.url ?? '/', base);
  const json = (value: unknown, status = 200) =>
    response.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(value));
  if (url.pathname.startsWith('/.well-known/oauth-protected-resource')) {
    return json({ resource: base, authorization_servers: [base] });
  }
  if (url.pathname.startsWith('/.well-known/')) {
    return json({
      issuer: base, authorization_endpoint: `${base}/authorize`, token_endpoint: `${base}/token`,
      registration_endpoint: `${base}/register`, response_types_supported: ['code'],
      client_id_metadata_document_supported: true,
      code_challenge_methods_supported: ['S256'], token_endpoint_auth_methods_supported: ['none'],
    });
  }
  if (url.pathname === '/register') return json({ ...JSON.parse(body), client_id: 'client-1' }, 201);
  if (url.pathname === '/token') {
    tokenRequests.push(new URLSearchParams(body));
    const n = tokenRequests.length;
    return json({ access_token: jwt, refresh_token: `refresh-${n}`, token_type: 'Bearer', expires_in: lifetime });
  }
  if (url.pathname === '/upload') return json({});
  if (url.pathname === '/file') return response.writeHead(200, { 'content-type': 'image/png' }).end(png);
  if (request.method !== 'POST') return response.writeHead(405).end();
  const message = JSON.parse(body);
  if (message.id === undefined) return response.writeHead(202).end();
  if (message.method === 'initialize') {
    return json({ jsonrpc: '2.0', id: message.id, result: {
      protocolVersion: message.params.protocolVersion, capabilities: { tools: {} },
      serverInfo: { name: 'fake', version: '1' },
    } });
  }
  const { name, arguments: args } = message.params;
  calls.push({ name, args });
  return json({ jsonrpc: '2.0', id: message.id, result: { content: [], ...tools[name](args) } });
});

before(async () => {
  await new Promise<void>(ready => server.listen(0, '127.0.0.1', ready));
  const address = server.address();
  base = `http://127.0.0.1:${typeof address === 'object' && address ? address.port : 0}`;
  setMagnificServerForTests(base, 0);
  setElevenLabsServerForTests(base, 0);
});
after(async () => {
  server.closeAllConnections();
  server.close();
  await rm(home, { recursive: true, force: true });
});
beforeEach(async () => {
  tokenRequests = [];
  calls = [];
  lifetime = 3600;
  jobStatus = 'completed';
  await rm(path.dirname(configPath), { recursive: true, force: true });
});

const service = () => new ProviderService(configPath, box);

async function settled(providers: InstanceType<typeof ProviderService>) {
  for (let i = 0; i < 100; i++) {
    const status = await providers.account('magnific').status();
    if (!status.pending) return status;
    await new Promise(done => setTimeout(done, 20));
  }
  throw new Error('sign-in never finished');
}

/** Plays the browser: answers the sign-in page's redirect. */
async function signIn(providers: InstanceType<typeof ProviderService>, answer: Record<string, string> = {}) {
  const page = new URL(await providers.signIn('magnific'));
  assert.equal(page.searchParams.get('code_challenge_method'), 'S256');
  const back = new URL(page.searchParams.get('redirect_uri')!);
  assert.equal(back.hostname, '127.0.0.1');
  back.search = new URLSearchParams({ code: 'c', state: page.searchParams.get('state')!, ...answer }).toString();
  await fetch(back);
  return settled(providers);
}

test('signing in stores only sealed tokens and enables the provider', async () => {
  const providers = service();
  const status = await signIn(providers);
  assert.deepEqual(status, { signedIn: true, pending: false, plan: 'Premium', credits: 100 });
  const stored = await readFile(configPath + '.sign-in', 'utf8');
  assert.ok(!stored.includes('refresh-1') && !stored.includes(jwt));
  assert.equal((await providers.listProviders()).find(p => p.id === 'magnific')?.enabled, true);
  await providers.signOut('magnific');
  assert.equal((await providers.account('magnific').status()).signedIn, false);
  assert.equal((await providers.listProviders()).find(p => p.id === 'magnific')?.enabled, false);
});

test('a wrong state or a refusal saves nothing', async () => {
  const answers: Record<string, string>[] = [{ state: 'other' }, { error: 'access_denied' }];
  for (const answer of answers) {
    const status = await signIn(service(), answer);
    assert.equal(status.signedIn, false);
    assert.ok(status.error);
  }
  assert.equal(tokenRequests.length, 0);
});

test('a CLI without the secret box cannot sign in', async () => {
  const providers = new ProviderService(configPath, undefined);
  await assert.rejects(providers.signIn('magnific'), /desktop app/);
});

test('concurrent calls refresh once and keep the rotated token', async () => {
  lifetime = 1;
  const providers = service();
  const page = new URL(await providers.signIn('magnific'));
  const back = new URL(page.searchParams.get('redirect_uri')!);
  back.search = new URLSearchParams({ code: 'c', state: page.searchParams.get('state')! }).toString();
  await fetch(back);
  while (tokenRequests.length < 1) await new Promise(done => setTimeout(done, 10));
  lifetime = 3600;
  while (!await providers.account('magnific').signedIn()) await new Promise(done => setTimeout(done, 20));
  await Promise.all([1, 2, 3].map(() => providers.account('magnific').listModels({ modality: 'image' })));
  const refreshes = tokenRequests.filter(body => body.get('grant_type') === 'refresh_token');
  assert.equal(refreshes.length, 1);
  assert.equal(refreshes[0].get('refresh_token'), 'refresh-1');
});

test('only recommended models are listed unless all are asked for', async () => {
  const providers = service();
  await signIn(providers);
  const ids = async () => (await providers.listModels({ providerId: 'magnific' })).map(model => model.id);
  assert.deepEqual(await ids(), ['magnific:auto', 'magnific:kling-25']);
  await providers.upsertProvider({ id: 'magnific', showAllModels: true });
  assert.deepEqual(await ids(), ['magnific:auto', 'magnific:hidden', 'magnific:kling-25', 'magnific:plain']);
});

test('the text list keeps each model own fields', () => {
  const [kling] = parseModelText(videoList);
  assert.deepEqual(kling.durations, ['5', '10']);
  assert.deepEqual(kling.aspectRatios, ['16:9', '9:16']);
});

test('an image is submitted once and downloaded', async () => {
  const providers = service();
  await signIn(providers);
  const made = await providers.generateImage({ prompt: 'apple', providerId: 'magnific' });
  assert.deepEqual(made.outputs[0].buffer, png);
  const submitted = calls.filter(call => call.name === 'images_generate');
  assert.equal(submitted.length, 1);
  assert.equal(submitted[0].args.mode, 'auto');
});

test('a reference image is uploaded before the job', async () => {
  const providers = service();
  await signIn(providers);
  await (providers.account('magnific') as MagnificAccount).generateImage({ model: 'magnific:auto', prompt: 'apple', referenceImages: [png] });
  assert.deepEqual(calls.find(call => call.name === 'images_generate')?.args.references,
    [{ type: 'image', identifier: 'ref1' }]);
});

test('a failed job is reported and never resubmitted', async () => {
  const providers = service();
  await signIn(providers);
  jobStatus = 'failed';
  await assert.rejects(providers.generateImage({ prompt: 'apple', providerId: 'magnific' }), /failed/);
  assert.equal(calls.filter(call => call.name === 'images_generate').length, 1);
});

test('a video job is saved before waiting and can be recovered', async () => {
  const providers = service();
  await signIn(providers);
  const receipts: any[] = [];
  const made = await providers.generateVideo({
    model: 'magnific:kling-25', providerId: 'magnific', prompt: 'apple', duration: 7,
    onReceipt: async receipt => { receipts.push({ ...receipt, waited: calls.some(c => c.name === 'creations_wait') }); },
  });
  assert.equal(made.predictionId, 'vid1');
  assert.deepEqual(receipts.map(r => [r.status, r.waited]), [['pending', false], ['succeeded', true]]);
  assert.equal(calls.find(call => call.name === 'video_generate')?.args.duration, 5);

  calls = [];
  const states: string[] = [];
  const order = { ...receipts[0], take: { modelId: 'magnific:kling-25' } } as VideoOrder;
  const buffer = await providers.recoverVideo(order, async status => { states.push(status); });
  assert.deepEqual(buffer, png);
  assert.deepEqual(states, ['succeeded']);
  assert.ok(!calls.some(call => call.name === 'video_generate'));
});

async function signInElevenLabs(providers: InstanceType<typeof ProviderService>) {
  const page = new URL(await providers.signIn('elevenlabs'));
  const back = new URL(page.searchParams.get('redirect_uri')!);
  back.search = new URLSearchParams({ code: 'c', state: page.searchParams.get('state')! }).toString();
  await fetch(back);
  for (let i = 0; i < 100; i++) {
    const status = await providers.account('elevenlabs').status();
    if (!status.pending) return { page, status };
    await new Promise(done => setTimeout(done, 20));
  }
  throw new Error('sign-in never finished');
}

test('ElevenLabs signs in as the published client and asks only for what it uses', async () => {
  const { page, status } = await signInElevenLabs(service());
  const published = JSON.parse(await readFile(new URL('../../docs/oauth/client.json', import.meta.url), 'utf8'));
  assert.equal(page.searchParams.get('client_id'), published.client_id);
  assert.deepEqual([page.searchParams.get('redirect_uri')], published.redirect_uris);
  assert.equal(page.searchParams.get('scope'), 'user_read text_to_speech flows image_video_generation');
  assert.deepEqual(status, { signedIn: true, pending: false, plan: 'free', credits: 60 });
});

test('ElevenLabs lists recommended generation models with voice names', async () => {
  const providers = service();
  await signInElevenLabs(providers);
  const models = await providers.listModels({ providerId: 'elevenlabs' });
  assert.deepEqual(models.map(model => model.id),
    ['elevenlabs:gpt-image-2', 'elevenlabs:eleven_v4', 'elevenlabs:eleven_music_v2_5']);
  assert.equal(models[1].capabilities?.voiceNames?.bella, 'Bella');
  await providers.upsertProvider({ id: 'elevenlabs', showAllModels: true });
  const all = (await providers.listModels({ providerId: 'elevenlabs' })).map(model => model.id);
  assert.ok(all.includes('elevenlabs:krea-3') && !all.includes('elevenlabs:topaz-image-upscale-v2'));
});

test('an ElevenLabs image sends only accepted settings and its reference', async () => {
  const providers = service();
  await signInElevenLabs(providers);
  const made = await providers.generateImage({
    prompt: 'apple', providerId: 'elevenlabs', aspectRatio: '16:9', resolution: '4k', referenceImages: [png],
  });
  assert.deepEqual(made.outputs[0].buffer, png);
  const submitted = calls.filter(call => call.name === 'creative_generate_image');
  assert.equal(submitted.length, 1);
  assert.deepEqual(submitted[0].args, {
    prompt: 'apple', model_id: 'gpt-image-2', generations_count: 1,
    model_parameters: { aspect_ratio: '16:9' }, flow_id: 'flow1', connect_from: ['node1'],
  });
});

test('ElevenLabs speech uses a stock voice and music takes a length', async () => {
  const providers = service();
  await signInElevenLabs(providers);
  const speech = await providers.generateAudio({ prompt: 'hello', providerId: 'elevenlabs' });
  assert.equal(speech.voiceId, 'bella');
  await providers.generateAudio({ prompt: 'theme', providerId: 'elevenlabs', mode: 'text-to-music', duration: 45 });
  assert.deepEqual(calls.find(call => call.name === 'creative_generate_in_flow')?.args.model_parameters,
    { duration_seconds: 45 });
});

test('a failed ElevenLabs job is reported and never resubmitted', async () => {
  const providers = service();
  await signInElevenLabs(providers);
  jobStatus = 'failed';
  await assert.rejects(providers.generateAudio({ prompt: 'hello', providerId: 'elevenlabs' }), /moderation/);
  assert.equal(calls.filter(call => call.name === 'creative_generate_speech').length, 1);
});

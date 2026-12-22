// Magnific through its hosted MCP server: the user signs in with their own
// account and generations spend that account's credits.
import { createHash, randomBytes } from 'node:crypto';
import { auth, type OAuthClientProvider } from '@modelcontextprotocol/sdk/client/auth.js';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';
import type { OAuthClientInformationMixed, OAuthTokens } from '@modelcontextprotocol/sdk/shared/auth.js';
import { BRAND } from '../../shared/brand.ts';
import { NodeValidationError } from '../../shared/node-validation.ts';
import type { ModelDescriptor, ModelModality, ProviderAccountStatus } from '../../shared/types.ts';
import { downloadMediaOutput } from './atlascloud.ts';
import { withProviderConfigLock } from './config-lock.ts';
import { compatibleFetch, readCompatibleImage } from './compatible.ts';
import type { SecretBox } from './desktop-secrets.ts';
import { MissingProviderCredentialsError } from './errors.ts';
import { attempt, cancelAttempt, finishAttempt, oneAtATime, startAttempt } from './oauth/attempts.ts';
import { listenLoopback } from './oauth/loopback.ts';
import { readRecord, writeRecord } from './oauth/records.ts';

export const MAGNIFIC_ID = 'magnific';
let serverUrl = 'https://mcp.magnific.com';
let pollSeconds = 40;

export function setMagnificServerForTests(url = 'https://mcp.magnific.com', poll = 40) {
  serverUrl = url;
  pollSeconds = poll;
}

interface Session {
  client: OAuthClientInformationMixed;
  tokens: OAuthTokens;
  expiresAt: number;
}

const notSignedIn = () => new MissingProviderCredentialsError('Sign in to Magnific in Settings → Model providers.');

type Json = Record<string, any>;

export class MagnificAccount {
  private readonly configPath: string;
  private readonly secrets?: SecretBox;

  constructor(configPath: string, secrets?: SecretBox) {
    this.configPath = configPath;
    this.secrets = secrets;
  }

  private get key() {
    return JSON.stringify([this.configPath, MAGNIFIC_ID]);
  }

  private read() {
    return this.secrets
      ? readRecord<Session>(this.configPath, this.secrets, MAGNIFIC_ID, serverUrl)
      : Promise.resolve(undefined);
  }

  private write(session?: Session) {
    return writeRecord(this.configPath, this.secrets!, MAGNIFIC_ID, serverUrl, session);
  }

  async signedIn() {
    return Boolean(await this.read());
  }

  /** Starts a sign-in and returns the page the app should open. */
  async signIn(onSignedIn: () => Promise<unknown>): Promise<string> {
    if (!this.secrets) throw new MissingProviderCredentialsError(`Sign in from the ${BRAND.displayName} desktop app.`);
    cancelAttempt(this.key);
    const listener = await listenLoopback();
    const state = startAttempt(this.key, listener.close);
    const expected = randomBytes(16).toString('hex');
    let client: OAuthClientInformationMixed | undefined;
    let tokens: OAuthTokens | undefined;
    let verifier = '';
    let page = '';
    const flow: OAuthClientProvider = {
      redirectUrl: listener.redirectUri,
      clientMetadata: {
        client_name: BRAND.displayName,
        redirect_uris: [listener.redirectUri],
        grant_types: ['authorization_code', 'refresh_token'],
        response_types: ['code'],
        token_endpoint_auth_method: 'none',
      },
      state: () => expected,
      clientInformation: () => client,
      saveClientInformation: value => { client = value; },
      tokens: () => undefined,
      saveTokens: value => { tokens = value; },
      redirectToAuthorization: url => { page = url.href; },
      saveCodeVerifier: value => { verifier = value; },
      codeVerifier: () => verifier,
    };
    try {
      await auth(flow, { serverUrl });
      if (!page) throw new Error('Magnific did not offer a sign-in page.');
    } catch (error) {
      listener.close();
      throw error;
    }
    finishAttempt(this.key, state, async current => {
      const query = await listener.callback;
      if (query.get('state') !== expected) throw new Error('Sign-in answer did not match the request.');
      const refused = query.get('error');
      if (refused) throw new Error(`Sign-in refused: ${refused}`);
      await auth(flow, { serverUrl, authorizationCode: query.get('code') ?? '' });
      if (!client || !tokens) throw new Error('Sign-in returned no token.');
      if (!current()) return;
      await this.write({ client, tokens, expiresAt: expiry(tokens) });
      await onSignedIn();
    });
    return page;
  }

  async signOut() {
    cancelAttempt(this.key);
    if (!this.secrets) return;
    await this.write(undefined);
  }

  async status(): Promise<ProviderAccountStatus> {
    const last = attempt(this.key);
    const signedIn = await this.signedIn();
    const status: ProviderAccountStatus = {
      signedIn,
      pending: Boolean(last && !last.done),
      ...(last?.error && { error: last.error }),
    };
    if (signedIn && !status.pending) {
      try {
        const balance = await this.call('account_balance', {});
        status.plan = balance.plan?.productName;
        status.credits = balance.credits?.available;
      } catch (error) {
        status.error = String((error as Error).message);
      }
    }
    return status;
  }

  private async accessToken(): Promise<string> {
    const fresh = (session: Session) => session.expiresAt - 60_000 > Date.now();
    let session = await this.read();
    if (!session) throw notSignedIn();
    if (fresh(session)) return session.tokens.access_token;
    // Refresh tokens can be single-use, so only one refresh may run at a time.
    return oneAtATime(this.key, () => withProviderConfigLock(this.configPath + '.sign-in.refresh', async () => {
      const current = await this.read();
      if (!current) throw notSignedIn();
      if (fresh(current)) return current.tokens.access_token;
      let tokens: OAuthTokens | undefined;
      const flow: OAuthClientProvider = {
        redirectUrl: 'http://127.0.0.1/callback',
        clientMetadata: { client_name: BRAND.displayName, redirect_uris: ['http://127.0.0.1/callback'] },
        clientInformation: () => current.client,
        tokens: () => current.tokens,
        saveTokens: value => { tokens = value; },
        redirectToAuthorization: () => { throw notSignedIn(); },
        saveCodeVerifier: () => {},
        codeVerifier: () => '',
      };
      await auth(flow, { serverUrl });
      if (!tokens) throw notSignedIn();
      const merged = { ...current.tokens, ...tokens };
      await this.write({ client: current.client, tokens: merged, expiresAt: expiry(merged) });
      return merged.access_token;
    }));
  }

  /** One tool call on a fresh connection. It is never retried: it may cost credits. */
  private async call(name: string, args: Json, signal?: AbortSignal): Promise<Json> {
    const token = await this.accessToken();
    const transport = new StreamableHTTPClientTransport(new URL(serverUrl), {
      requestInit: { headers: { authorization: `Bearer ${token}` } },
    });
    const client = new Client({ name: BRAND.displayName, version: '1.0.0' });
    await client.connect(transport);
    try {
      const result = await client.callTool({ name, arguments: args }, undefined, { signal, timeout: 120_000 });
      const text = (result.content as Array<{ type: string; text?: string }> | undefined)
        ?.map(part => part.text ?? '').join('\n') ?? '';
      if (result.isError) throw new Error(`Magnific: ${text.slice(0, 500) || name + ' failed'}`);
      return (result.structuredContent as Json | undefined) ?? { text };
    } finally {
      await client.close().catch(() => {});
    }
  }

  private async catalog(modality: 'image' | 'video', signal?: AbortSignal): Promise<CatalogRow[]> {
    if (modality === 'image') return (await this.call('images_models_list', {}, signal)).models ?? [];
    return parseModelText((await this.call('video_models_list', {}, signal)).text ?? '');
  }

  async listModels(opts: { showAll?: boolean; modality?: ModelModality; signal?: AbortSignal } = {}): Promise<ModelDescriptor[]> {
    if (opts.modality === 'text' || opts.modality === 'audio' || !await this.signedIn()) return [];
    const kinds = opts.modality ? [opts.modality as 'image' | 'video'] : ['image', 'video'] as const;
    const lists = await Promise.all(kinds.map(async kind => (await this.catalog(kind, opts.signal))
      .filter(row => row.available !== false && (opts.showAll || row.agentRecommendation !== undefined))
      .map(row => describe(row, kind))));
    return lists.flat();
  }

  private async upload(input: string | Buffer, signal?: AbortSignal): Promise<string> {
    let source = await readCompatibleImage(input);
    if (typeof source === 'string') {
      const fetched = await downloadMediaOutput(source, { signal });
      source = await readCompatibleImage(fetched.buffer);
    }
    if (typeof source === 'string') throw new NodeValidationError('Cannot read source image.');
    const mimeType = `image/${source.format}`;
    const target = await this.call('creations_request_upload', { mimeType }, signal);
    const sent = await compatibleFetch(target.proxyUploadUrl, {
      method: 'PUT', headers: { 'content-type': mimeType }, body: new Uint8Array(source.bytes), signal,
    });
    if (!sent.ok) throw new Error(`Magnific upload failed (${sent.status}).`);
    const made = await this.call('creations_finalize_upload', { path: target.path }, signal);
    const identifier = made.identifier ?? made.results?.[0]?.identifier;
    if (!identifier) throw new Error('Magnific did not accept the uploaded image.');
    return identifier;
  }

  private async submit(tool: 'images_generate' | 'video_generate', args: Json, signal?: AbortSignal) {
    const made = await this.call(tool, args, signal);
    const creation = made.creation ?? made.creations?.[0];
    if (!creation?.identifier) throw new Error(`Magnific did not start the job. ${made.instruction ?? made.text ?? ''}`.trim());
    return creation.identifier as string;
  }

  /** The finished file's URL, or undefined while the job still runs at the deadline. */
  private async wait(id: string, deadlineMs: number, signal?: AbortSignal, progress?: (seconds: number) => void) {
    const started = Date.now();
    do {
      signal?.throwIfAborted();
      const asked = Date.now();
      const answer = await this.call('creations_wait', { creationIdentifiers: [id], timeoutSeconds: pollSeconds }, signal);
      const row = answer.results?.find((item: Json) => item.identifier === id);
      if (row?.status === 'completed') {
        const url = row.results?.url ?? row.results?.[0]?.url;
        if (!url) throw new Error('Magnific finished without a file.');
        return { url: url as string };
      }
      if (row && (answer.allTerminal || /fail|error|cancel|reject|moderat/i.test(row.status))) {
        return { failed: String(row.failureReason ?? `Magnific job ${row.status}.`) };
      }
      progress?.(Math.round((Date.now() - started) / 1000));
      // The server normally holds the request open; do not spin if it answers at once.
      if (Date.now() - asked < 1000 && pollSeconds) await new Promise(done => setTimeout(done, 3000));
    } while (Date.now() - started < deadlineMs);
    return {};
  }

  async generateImage(req: {
    model: string; prompt: string; aspectRatio?: string; resolution?: string;
    referenceImages?: (string | Buffer)[]; signal?: AbortSignal; onProgress?: (seconds: number) => void;
  }) {
    const slug = slugOf(req.model);
    const row = (await this.catalog('image', req.signal)).find(item => item.slug === slug);
    const references = [];
    for (const image of req.referenceImages ?? []) {
      references.push({ type: 'image', identifier: await this.upload(image, req.signal) });
    }
    const id = await this.submit('images_generate', {
      prompt: req.prompt, count: 1, mode: slug,
      ...pick('aspectRatio', req.aspectRatio, row?.aspectRatios),
      ...pick('resolution', req.resolution?.toLowerCase(), row?.resolutions),
      ...(references.length && { references }),
    }, req.signal);
    const done = await this.wait(id, 10 * 60_000, req.signal, req.onProgress);
    if (done.failed) throw new Error(done.failed);
    if (!done.url) throw new Error(`Magnific is still working on this image. Find it in your Magnific creations (${id}).`);
    return { predictionId: id, output: await downloadMediaOutput(done.url, { signal: req.signal }) };
  }

  /** Submits a video and returns its job id without waiting, so the id can be saved first. */
  async startVideo(req: {
    model: string; prompt: string; duration?: number; aspectRatio?: string; resolution?: string; generateAudio?: boolean;
    image?: string | Buffer; lastImage?: string | Buffer; referenceImages?: (string | Buffer)[]; signal?: AbortSignal;
  }) {
    const slug = slugOf(req.model);
    const row = (await this.catalog('video', req.signal)).find(item => item.slug === slug);
    if (!row) throw new NodeValidationError('This Magnific video model is no longer listed. Choose another one.');
    const duration = nearest(req.duration ?? 5, row.durations?.map(Number));
    const aspectRatio = req.aspectRatio && row.aspectRatios?.includes(req.aspectRatio) ? req.aspectRatio : row.aspectRatios?.[0];
    const resolution = [req.resolution, '720p'].find(value => value && row.resolutions?.includes(value)) ?? row.resolutions?.[0];
    const keyframes: Json = {};
    if (req.image) keyframes.start = { type: 'image', url: await this.upload(req.image, req.signal) };
    if (req.lastImage) keyframes.end = { type: 'image', url: await this.upload(req.lastImage, req.signal) };
    const references = [];
    for (const image of req.referenceImages ?? []) {
      if (image === req.image || image === req.lastImage) continue;
      references.push({ type: 'image', url: await this.upload(image, req.signal) });
    }
    return this.submit('video_generate', {
      slug, prompt: req.prompt, duration,
      ...(aspectRatio && { aspectRatio }), ...(resolution && { resolution }),
      ...((keyframes.start || keyframes.end) && { keyframes }),
      ...(references.length && { references }),
      ...(req.generateAudio !== undefined && { withSoundEffects: req.generateAudio }),
    }, req.signal);
  }

  async finishVideo(id: string, signal?: AbortSignal, progress?: (seconds: number) => void) {
    const done = await this.wait(id, 30 * 60_000, signal, progress);
    if (!done.url) return { failed: done.failed };
    return { buffer: (await downloadMediaOutput(done.url, { signal })).buffer };
  }

  /** Ties a saved video order to the account that paid for it. */
  async accountHash() {
    const token = (await this.read())?.tokens.access_token;
    let subject = '';
    try { subject = JSON.parse(Buffer.from(token?.split('.')[1] ?? '', 'base64url').toString('utf8')).sub ?? ''; } catch {
      // fail-open: an opaque token names no account, so the hash covers the server only.
    }
    return createHash('sha256').update(JSON.stringify([MAGNIFIC_ID, serverUrl, subject])).digest('hex');
  }
}

const expiry = (tokens: OAuthTokens) => Date.now() + (tokens.expires_in ?? 3600) * 1000;
const slugOf = (model: string) => model.replace(/^magnific:/, '');

function pick(field: string, value: string | undefined, allowed?: string[]) {
  return value && value !== 'auto' && allowed?.includes(value) ? { [field]: value } : {};
}

function nearest(wanted: number, allowed?: number[]) {
  return allowed?.length ? allowed.reduce((best, n) => Math.abs(n - wanted) < Math.abs(best - wanted) ? n : best) : wanted;
}

export interface CatalogRow {
  slug: string;
  name?: string;
  available?: boolean;
  agentRecommendation?: unknown;
  supportsReferences?: boolean;
  aspectRatios?: string[];
  resolutions?: string[];
  durations?: (string | number)[];
}

function describe(row: CatalogRow, modality: 'image' | 'video'): ModelDescriptor {
  return {
    id: `magnific:${row.slug}`,
    name: row.name ?? row.slug,
    displayName: row.name ?? row.slug,
    providerId: MAGNIFIC_ID,
    providerKind: 'mcp-account',
    modality,
    categories: [],
    costTier: 'standard',
    supportsReferenceImages: row.supportsReferences === true,
    isDefault: row.slug === 'auto',
  };
}

// The video list arrives as indented text rather than JSON. Only each model's
// own top-level fields are needed.
export function parseModelText(text: string): CatalogRow[] {
  return text.split(/\n(?=  - slug:)/).flatMap(block => {
    const slug = /^  - slug: (\S+)/.exec(block)?.[1];
    if (!slug) return [];
    const row: Record<string, unknown> = { slug };
    for (const [, key, list, value] of block.matchAll(/^    (\w+)(\[\d+\])?:(.*)$/gm)) {
      const clean = (raw: string) => raw.trim().replace(/^"(.*)"$/, '$1');
      row[key] = list ? value.split(',').map(clean).filter(Boolean)
        : value.trim() === 'true' ? true : value.trim() === 'false' ? false
        : value.trim() ? clean(value) : {};
    }
    return [row as unknown as CatalogRow];
  });
}

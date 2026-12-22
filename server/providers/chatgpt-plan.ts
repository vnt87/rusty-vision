// Sign in with ChatGPT: text requests on the user's own plan, through OpenAI's
// preview for open-source apps that run locally.
import { createHash, randomBytes, randomUUID } from 'node:crypto';
import { createParser } from 'eventsource-parser';
import { BRAND } from '../../shared/brand.ts';
import type { ModelDescriptor, ModelModality, ProviderAccountStatus } from '../../shared/types.ts';
import type { ChatMessage } from './atlascloud.ts';
import { compatibleFetch } from './compatible.ts';
import { withProviderConfigLock } from './config-lock.ts';
import type { SecretBox } from './desktop-secrets.ts';
import { MissingProviderCredentialsError } from './errors.ts';
import { attempt, cancelAttempt, finishAttempt, oneAtATime, startAttempt } from './oauth/attempts.ts';
import { listenLoopback } from './oauth/loopback.ts';
import { readRecord, writeRecord } from './oauth/records.ts';
import { readConfigBytes, writePrivateConfig } from './private-config.ts';

export const CHATGPT_ID = 'chatgpt';
const SCOPE = 'openid profile email offline_access resource.invoke chatgpt.tokens.use.direct';
const PLAN_SCOPE = 'chatgpt.tokens.use.direct';
let issuer = 'https://auth.openai.com';
let api = 'https://api.openai.com/v1';
// The documented example port; any other loopback port is allowed too.
let preferredPort = 1455;

export function setChatGptServerForTests(base?: string) {
  issuer = base ?? 'https://auth.openai.com';
  api = base ? `${base}/v1` : 'https://api.openai.com/v1';
  preferredPort = base ? 0 : 1455;
}

/** `clientId` outlives a sign-out: OpenAI asks apps to register only once. */
interface Record_ {
  clientId: string;
  subject?: string;
  tokens?: { access: string; refresh: string; expiresAt: number };
}

const notSignedIn = () => new MissingProviderCredentialsError('Sign in to ChatGPT in Settings → Model providers.');
const DEAD_TOKEN = new Set(['invalid_grant', 'invalid_refresh_token', 'token_expired',
  'refresh_token_expired', 'refresh_token_invalidated', 'refresh_token_reused']);

const random = () => randomBytes(32).toString('base64url');

async function json(response: Response): Promise<any> {
  const text = await response.text();
  try {
    return JSON.parse(text);
  } catch {
    // fail-open: the raw text is the best error message there is.
    return { detail: text.slice(0, 300) };
  }
}

const errorCode = (body: any): string | undefined =>
  typeof body?.error === 'string' ? body.error : body?.error?.code;

function failure(body: any, status: number): Error {
  const code = errorCode(body);
  if (code === 'subscription_sharing_usage_limit_exceeded') {
    return new Error('ChatGPT usage limit reached. See https://chatgpt.com/settings/usage.');
  }
  if (code === 'subscription_sharing_user_not_eligible') {
    return new Error('This ChatGPT account cannot use its plan in other apps.');
  }
  const detail = body?.error?.message ?? body?.error_description ?? body?.detail ?? code ?? 'request failed';
  return new Error(`ChatGPT (${status}): ${String(detail).slice(0, 300)}`);
}

export class ChatGptAccount {
  private readonly configPath: string;
  private readonly secrets?: SecretBox;

  constructor(configPath: string, secrets?: SecretBox) {
    this.configPath = configPath;
    this.secrets = secrets;
  }

  private get key() {
    return JSON.stringify([this.configPath, CHATGPT_ID]);
  }

  private read() {
    return this.secrets
      ? readRecord<Record_>(this.configPath, this.secrets, CHATGPT_ID, api)
      : Promise.resolve(undefined);
  }

  private write(record?: Record_) {
    return writeRecord(this.configPath, this.secrets!, CHATGPT_ID, api, record);
  }

  async signedIn() {
    return Boolean((await this.read())?.tokens);
  }

  /** A stable id for this installation. It is not a secret and names no one. */
  private async hostId(): Promise<string> {
    const file = this.configPath + '.host-id';
    return withProviderConfigLock(file, async assertLocked => {
      const saved = await readConfigBytes(file).catch(error => {
        if (error.code !== 'ENOENT') throw error;
        return undefined;
      });
      if (saved?.length) return saved.toString('utf8');
      const made = `urn:uuid:${randomUUID()}`;
      await writePrivateConfig(file, made, false, assertLocked);
      return made;
    });
  }

  /** Starts a sign-in and returns the page the app should open. */
  async signIn(onSignedIn: () => Promise<unknown>): Promise<string> {
    if (!this.secrets) throw new MissingProviderCredentialsError(`Sign in from the ${BRAND.displayName} desktop app.`);
    cancelAttempt(this.key);
    const saved = (await this.read())?.clientId;
    const host = await this.hostId();
    const listener = await listenLoopback('/auth/callback', 300_000, preferredPort);
    const state = startAttempt(this.key, listener.close);
    const expected = random(), nonce = random(), verifier = random();
    const page = new URL(`${issuer}/api/accounts/authorize`);
    page.search = new URLSearchParams({
      client_id: saved ?? 'dynamic_agent_client', response_type: 'code', redirect_uri: listener.redirectUri,
      scope: SCOPE, resource: api, state: expected, nonce, ext_agent_host_id: host,
      ...(!saved && { agent_name_hint: BRAND.displayName }),
      code_challenge: createHash('sha256').update(verifier).digest('base64url'),
      code_challenge_method: 'S256',
    }).toString();
    finishAttempt(this.key, state, async current => {
      const query = await listener.callback;
      if (query.get('state') !== expected) throw new Error('Sign-in answer did not match the request.');
      const refused = query.get('error');
      if (refused) throw new Error(`Sign-in refused: ${refused}`);
      const issued = query.get('client_id');
      if (saved && issued && issued !== saved) throw new Error('Sign-in returned another app registration.');
      const clientId = issued ?? saved;
      if (!clientId) throw new Error('OpenAI did not register the app.');
      const response = await this.token({
        grant_type: 'authorization_code', client_id: clientId, code: query.get('code') ?? '',
        code_verifier: verifier, redirect_uri: listener.redirectUri, resource: api,
      });
      const body = await json(response);
      if (!response.ok) {
        // A registration OpenAI no longer knows must not block every later try.
        if (errorCode(body) === 'invalid_client' && current()) await this.write(undefined);
        throw failure(body, response.status);
      }
      if (!String(body.scope).split(' ').includes(PLAN_SCOPE)) {
        throw new Error('ChatGPT did not allow this app to use your plan.');
      }
      // The ID token came straight from the token endpoint over TLS, which
      // OpenID Connect accepts in place of checking its signature.
      const claims = JSON.parse(Buffer.from(String(body.id_token).split('.')[1] ?? '', 'base64url').toString('utf8'));
      if (claims.iss !== issuer || ![claims.aud].flat().includes(clientId) || claims.nonce !== nonce ||
          !claims.sub || claims.exp * 1000 < Date.now()) {
        throw new Error('Sign-in returned an invalid identity.');
      }
      if (!current()) return;
      await this.write({ clientId, subject: claims.sub, tokens: tokensFrom(body) });
      await onSignedIn();
    });
    return page.href;
  }

  private token(fields: Record<string, string>) {
    return compatibleFetch(`${issuer}/api/accounts/oauth/token`, {
      method: 'POST', body: new URLSearchParams(fields), redirect: 'error',
      signal: AbortSignal.timeout(30_000),
    });
  }

  async signOut() {
    cancelAttempt(this.key);
    const record = await this.read();
    if (!record) return;
    await this.write({ clientId: record.clientId });
    if (!record.tokens) return;
    // fail-open: the local tokens are already gone; revoking them is a courtesy.
    await this.revoke(record).catch(() => {});
  }

  private async revoke(record: Record_) {
    const found = await compatibleFetch(`${issuer}/.well-known/openid-configuration`,
      { signal: AbortSignal.timeout(10_000) });
    const endpoint = (await json(found)).revocation_endpoint;
    if (!endpoint) return;
    await compatibleFetch(endpoint, {
      method: 'POST', redirect: 'error', signal: AbortSignal.timeout(10_000),
      body: new URLSearchParams({
        token: record.tokens!.refresh, token_type_hint: 'refresh_token', client_id: record.clientId,
      }),
    });
  }

  async status(): Promise<ProviderAccountStatus> {
    const last = attempt(this.key);
    return {
      signedIn: await this.signedIn(),
      pending: Boolean(last && !last.done),
      ...(last?.error && { error: last.error }),
    };
  }

  /** The route that text consent is bound to: the account, not its rotating token. */
  async textRoute() {
    const record = await this.read();
    return record?.tokens
      ? { providerId: CHATGPT_ID, baseUrl: api, apiKey: `chatgpt:${record.subject}` }
      : undefined;
  }

  /** A current token, refreshed if it is about to expire. */
  async accessToken(): Promise<string> {
    const fresh = (record: Record_) => record.tokens!.expiresAt - 60_000 > Date.now();
    const record = await this.read();
    if (!record?.tokens) throw notSignedIn();
    if (fresh(record)) return record.tokens.access;
    return oneAtATime(this.key, () => withProviderConfigLock(this.configPath + '.sign-in.refresh-chatgpt', async () => {
      const current = await this.read();
      if (!current?.tokens) throw notSignedIn();
      if (fresh(current)) return current.tokens.access;
      const response = await this.token({
        grant_type: 'refresh_token', client_id: current.clientId,
        refresh_token: current.tokens.refresh, resource: api,
      });
      const body = await json(response);
      if (!response.ok) {
        if (!DEAD_TOKEN.has(errorCode(body) ?? '')) throw failure(body, response.status);
        await this.write({ clientId: current.clientId });
        throw notSignedIn();
      }
      const tokens = tokensFrom(body, current.tokens.refresh);
      await this.write({ ...current, tokens });
      return tokens.access;
    }));
  }

  async listModels(opts: { modality?: ModelModality; signal?: AbortSignal } = {}): Promise<ModelDescriptor[]> {
    if ((opts.modality && opts.modality !== 'text') || !await this.signedIn()) return [];
    const response = await compatibleFetch(`${api}/models`, {
      headers: { authorization: `Bearer ${await this.accessToken()}` }, redirect: 'error',
      signal: AbortSignal.any([AbortSignal.timeout(15_000), ...(opts.signal ? [opts.signal] : [])]),
    });
    const body = await json(response);
    if (!response.ok) throw failure(body, response.status);
    return (body.models ?? []).filter((row: any) => row.visibility === 'list').map((row: any): ModelDescriptor => ({
      id: `chatgpt:${row.slug}`, name: row.display_name ?? row.slug, displayName: row.display_name ?? row.slug,
      providerId: CHATGPT_ID, providerKind: 'chatgpt-plan', modality: 'text', categories: [], costTier: 'standard',
    }));
  }

  /** One request. It is not retried, and nothing else is billed if it fails. */
  async generateText(req: {
    model: string; messages: ChatMessage[]; tools?: unknown[]; responseFormat?: { type: 'json_object' | 'text' };
    onDelta?: (delta: string) => void | Promise<void>; signal?: AbortSignal;
  }) {
    if (req.tools?.length) throw new Error('This request needs tools, which ChatGPT sign-in does not offer here.');
    const { instructions, input } = responsesInput(req.messages, req.responseFormat?.type === 'json_object');
    const response = await compatibleFetch(`${api}/responses`, {
      method: 'POST', redirect: 'error', signal: req.signal,
      headers: { authorization: `Bearer ${await this.accessToken()}`, 'content-type': 'application/json' },
      // The preview requires these two and rejects sampling and length limits.
      body: JSON.stringify({
        model: req.model.replace(/^chatgpt:/, ''), store: false, stream: true, instructions, input,
      }),
    });
    if (!response.ok || !response.body) throw failure(await json(response), response.status);
    let content = '';
    let completed = false;
    let failed: Error | undefined;
    const deltas: string[] = [];
    const parser = createParser({ onEvent: ({ data }) => {
      const event = JSON.parse(data);
      if (event.type === 'response.output_text.delta') {
        content += event.delta;
        deltas.push(event.delta);
      } else if (event.type === 'response.completed') completed = true;
      else if (['response.failed', 'response.incomplete', 'error'].includes(event.type)) {
        failed = failure({ error: event.response?.error ?? event.response?.incomplete_details ?? event }, 200);
      }
    } });
    const decoder = new TextDecoder();
    for await (const chunk of response.body) {
      parser.feed(decoder.decode(chunk, { stream: true }));
      for (const delta of deltas.splice(0)) await req.onDelta?.(delta);
    }
    if (failed) throw failed;
    if (!completed) throw new Error('ChatGPT ended the reply early.');
    return { content, toolCalls: [], finishReason: 'stop' };
  }
}

function tokensFrom(body: any, previousRefresh?: string) {
  const refresh = body.refresh_token ?? previousRefresh;
  if (!body.access_token || !refresh) throw new Error('Sign-in returned no lasting token.');
  return { access: body.access_token, refresh, expiresAt: Date.now() + (body.expires_in ?? 3600) * 1000 };
}

export async function chatGptFailure(response: Response): Promise<Error> {
  return failure(await json(response), response.status);
}

/** The agent library's Responses request, reshaped to what the preview accepts. */
export function chatGptRequestBody(body: string): string {
  const {
    temperature: _temperature, max_output_tokens: _limit, prompt_cache_retention: _retention,
    prompt_cache_options: _options, service_tier: _tier, input, instructions, model, ...request
  } = JSON.parse(body);
  const isSystem = (item: any) => item.role === 'system' || item.role === 'developer';
  const textOf = (content: any) => typeof content === 'string' ? content
    : (content ?? []).map((part: any) => part.text ?? '').join('\n');
  return JSON.stringify({
    ...request,
    model: String(model).replace(/^chatgpt:/, ''),
    instructions: [instructions, ...input.filter(isSystem).map((item: any) => textOf(item.content))]
      .filter(Boolean).join('\n\n') || 'You are a helpful assistant.',
    input: input.filter((item: any) => !isSystem(item)),
    store: false,
    stream: true,
  });
}

/** Chat messages as Responses input. System text becomes `instructions`. */
export function responsesInput(messages: readonly ChatMessage[], wantsJson = false) {
  const system: string[] = [];
  const input: object[] = [];
  for (const message of messages) {
    const content: unknown = message.content;
    const parts: any[] = typeof content === 'string' ? [{ type: 'text', text: content }]
      : Array.isArray(content) ? content : [];
    if (message.role === 'system') {
      system.push(...parts.map(part => part.text ?? ''));
      continue;
    }
    const reply = message.role === 'assistant';
    const converted = parts.flatMap((part): object[] => part.type === 'text'
      ? [{ type: reply ? 'output_text' : 'input_text', text: part.text }]
      : part.type === 'image_url' ? [{ type: 'input_image', image_url: part.image_url?.url ?? part.image_url }]
      : []);
    if (converted.length) input.push({ type: 'message', role: reply ? 'assistant' : 'user', content: converted });
  }
  if (wantsJson) system.push('Return only one valid JSON object, with no Markdown around it.');
  return { instructions: system.filter(Boolean).join('\n\n') || 'You are a helpful assistant.', input };
}

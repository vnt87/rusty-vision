// Sign-in and tool calls shared by the providers reached through a hosted MCP
// server. Generations spend the signed-in account's credits.
import { createHash, randomBytes } from 'node:crypto';
import { auth, type OAuthClientProvider } from '@modelcontextprotocol/sdk/client/auth.js';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';
import type { OAuthClientInformationMixed, OAuthTokens } from '@modelcontextprotocol/sdk/shared/auth.js';
import { BRAND } from '../../shared/brand.ts';
import type { ProviderAccountStatus } from '../../shared/types.ts';
import { withProviderConfigLock } from './config-lock.ts';
import type { SecretBox } from './desktop-secrets.ts';
import { MissingProviderCredentialsError } from './errors.ts';
import { attempt, cancelAttempt, finishAttempt, oneAtATime, startAttempt } from './oauth/attempts.ts';
import { listenLoopback } from './oauth/loopback.ts';
import { readRecord, writeRecord } from './oauth/records.ts';

interface Session {
  client: OAuthClientInformationMixed;
  tokens: OAuthTokens;
  expiresAt: number;
}

export type Json = Record<string, any>;

export interface SignInService {
  id: string;
  name: string;
  serverUrl: string;
  /** Scopes to ask for. Left out, the service's own default applies. */
  scope?: string;
  /** For services without registration: where this app's client description is published. */
  clientUrl?: string;
  /** The callback port that description names. */
  port?: number;
}

/** A provider used through its hosted MCP server, signed in with the user's own account. */
export abstract class McpAccount {
  private readonly configPath: string;
  private readonly secrets?: SecretBox;
  protected abstract get service(): SignInService;

  constructor(configPath: string, secrets?: SecretBox) {
    this.configPath = configPath;
    this.secrets = secrets;
  }

  private notSignedIn() {
    return new MissingProviderCredentialsError(`Sign in to ${this.service.name} in Settings → Model providers.`);
  }

  private get key() {
    return JSON.stringify([this.configPath, this.service.id]);
  }

  private read() {
    return this.secrets
      ? readRecord<Session>(this.configPath, this.secrets, this.service.id, this.service.serverUrl)
      : Promise.resolve(undefined);
  }

  private write(session?: Session) {
    return writeRecord(this.configPath, this.secrets!, this.service.id, this.service.serverUrl, session);
  }

  async signedIn() {
    return Boolean(await this.read());
  }

  /** Starts a sign-in and returns the page the app should open. */
  async signIn(onSignedIn: () => Promise<unknown>): Promise<string> {
    if (!this.secrets) throw new MissingProviderCredentialsError(`Sign in from the ${BRAND.displayName} desktop app.`);
    cancelAttempt(this.key);
    const { port, clientUrl } = this.service;
    const listener = await listenLoopback('/callback', undefined, port);
    if (port && !listener.redirectUri.includes(`:${port}/`)) {
      listener.close();
      throw new Error(`Another program is using port ${port}, which sign-in needs. Close it and try again.`);
    }
    const state = startAttempt(this.key, listener.close);
    const expected = randomBytes(16).toString('hex');
    let client: OAuthClientInformationMixed | undefined;
    let tokens: OAuthTokens | undefined;
    let verifier = '';
    let page = '';
    const flow: OAuthClientProvider = {
      redirectUrl: listener.redirectUri,
      ...(clientUrl && { clientMetadataUrl: clientUrl }),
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
      await auth(flow, { serverUrl: this.service.serverUrl, scope: this.service.scope });
      if (!page) throw new Error(`${this.service.name} did not offer a sign-in page.`);
    } catch (error) {
      listener.close();
      throw error;
    }
    finishAttempt(this.key, state, async current => {
      const query = await listener.callback;
      if (query.get('state') !== expected) throw new Error('Sign-in answer did not match the request.');
      const refused = query.get('error');
      if (refused) throw new Error(`Sign-in refused: ${refused}`);
      await auth(flow, { serverUrl: this.service.serverUrl, scope: this.service.scope, authorizationCode: query.get('code') ?? '' });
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
        Object.assign(status, await this.balance());
      } catch (error) {
        status.error = String((error as Error).message);
      }
    }
    return status;
  }

  protected abstract balance(): Promise<{ plan?: string; credits?: number }>;

  private async accessToken(): Promise<string> {
    const fresh = (session: Session) => session.expiresAt - 60_000 > Date.now();
    let session = await this.read();
    if (!session) throw this.notSignedIn();
    if (fresh(session)) return session.tokens.access_token;
    // Refresh tokens can be single-use, so only one refresh may run at a time.
    return oneAtATime(this.key, () => withProviderConfigLock(this.configPath + '.sign-in.refresh', async () => {
      const current = await this.read();
      if (!current) throw this.notSignedIn();
      if (fresh(current)) return current.tokens.access_token;
      let tokens: OAuthTokens | undefined;
      const flow: OAuthClientProvider = {
        redirectUrl: 'http://127.0.0.1/callback',
        clientMetadata: { client_name: BRAND.displayName, redirect_uris: ['http://127.0.0.1/callback'] },
        clientInformation: () => current.client,
        tokens: () => current.tokens,
        saveTokens: value => { tokens = value; },
        redirectToAuthorization: () => { throw this.notSignedIn(); },
        saveCodeVerifier: () => {},
        codeVerifier: () => '',
      };
      await auth(flow, { serverUrl: this.service.serverUrl, scope: this.service.scope });
      if (!tokens) throw this.notSignedIn();
      const merged = { ...current.tokens, ...tokens };
      await this.write({ client: current.client, tokens: merged, expiresAt: expiry(merged) });
      return merged.access_token;
    }));
  }

  /** One tool call on a fresh connection. It is never retried: it may cost credits. */
  protected async call(name: string, args: Json, signal?: AbortSignal): Promise<Json> {
    const token = await this.accessToken();
    const transport = new StreamableHTTPClientTransport(new URL(this.service.serverUrl), {
      requestInit: { headers: { authorization: `Bearer ${token}` } },
    });
    const client = new Client({ name: BRAND.displayName, version: '1.0.0' });
    await client.connect(transport);
    try {
      const result = await client.callTool({ name, arguments: args }, undefined, { signal, timeout: 120_000 });
      const text = (result.content as Array<{ type: string; text?: string }> | undefined)
        ?.map(part => part.text ?? '').join('\n') ?? '';
      if (result.isError) throw new Error(`${this.service.name}: ${text.slice(0, 500) || name + ' failed'}`);
      return (result.structuredContent as Json | undefined) ?? fromText(text);
    } finally {
      await client.close().catch(() => {});
    }
  }

  /** Ties a saved video order to the account that paid for it. */
  async accountHash() {
    const token = (await this.read())?.tokens.access_token;
    let subject = '';
    try { subject = JSON.parse(Buffer.from(token?.split('.')[1] ?? '', 'base64url').toString('utf8')).sub ?? ''; } catch {
      // fail-open: an opaque token names no account, so the hash covers the server only.
    }
    return createHash('sha256').update(JSON.stringify([this.service.id, this.service.serverUrl, subject])).digest('hex');
  }
}

const expiry = (tokens: OAuthTokens) => Date.now() + (tokens.expires_in ?? 3600) * 1000;

function fromText(text: string): Json {
  try {
    const value = JSON.parse(text);
    if (value && typeof value === 'object') return value;
  } catch {
    // fail-open: some tools answer in plain text, which the caller reads as such.
  }
  return { text };
}

export function pick(field: string, value: string | undefined, allowed?: string[]) {
  return value && value !== 'auto' && allowed?.includes(value) ? { [field]: value } : {};
}

export function nearest(wanted: number, allowed?: number[]) {
  return allowed?.length ? allowed.reduce((best, n) => Math.abs(n - wanted) < Math.abs(best - wanted) ? n : best) : wanted;
}

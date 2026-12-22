// Images through the user's Codex CLI: its built-in image generation runs on the
// ChatGPT plan it is signed in to, which Sign in with ChatGPT does not offer.
import { spawn } from 'node:child_process';
import { mkdtemp, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import path from 'node:path';
import type { ModelDescriptor } from '../../shared/types.ts';
import { resolveCliBinary } from '../agents/discovery.ts';
import { buildExternalAgentEnv } from '../agents/environment.ts';
import { agentInvocation, type AgentInvocation } from '../agents/invocation.ts';
import { readCompatibleImage } from './compatible.ts';
import { downloadMediaOutput } from './atlascloud.ts';

export const CODEX_ID = 'codex';
export const CODEX_IMAGE_MODEL = 'codex:image';
const LIMIT_MS = 10 * 60_000;

export const codexImageModel: ModelDescriptor = {
  id: CODEX_IMAGE_MODEL, name: 'ChatGPT (via Codex)', displayName: 'ChatGPT (via Codex)',
  providerId: CODEX_ID, providerKind: 'codex-cli', modality: 'image', categories: [], costTier: 'standard',
  supportsReferenceImages: true,
};

interface Launcher { command(args: string[]): Promise<AgentInvocation | undefined>; home(): string }

const installed: Launcher = {
  async command(args) {
    const bin = await resolveCliBinary('codex');
    return bin ? agentInvocation(bin, args) : undefined;
  },
  home: () => buildExternalAgentEnv().CODEX_HOME || path.join(homedir(), '.codex'),
};
let launcher = installed;
let checked: { at: number; ready: Promise<boolean> } | undefined;

export function setCodexForTests(script?: string, home?: string) {
  checked = undefined;
  launcher = script === undefined ? installed : {
    command: async args => ({ bin: process.execPath, args: [script, ...args] }),
    home: () => home!,
  };
}

/** Runs Codex to the end. Stopping it takes its child processes with it. */
async function run(args: string[], opts: { input?: string; cwd?: string; signal?: AbortSignal; limitMs: number }) {
  const command = await launcher.command(args);
  if (!command) return undefined;
  opts.signal?.throwIfAborted();
  const env = buildExternalAgentEnv(undefined, undefined, command.spawnOptions?.env);
  const child = spawn(command.bin, command.args, {
    ...command.spawnOptions, env, cwd: opts.cwd, windowsHide: true, detached: process.platform !== 'win32',
  });
  let out = '';
  let err = '';
  child.stdout!.setEncoding('utf8').on('data', chunk => { out += chunk; });
  child.stderr!.setEncoding('utf8').on('data', chunk => { err = (err + chunk).slice(-4000); });
  const stop = () => {
    if (!child.pid || child.exitCode !== null) return;
    if (process.platform === 'win32') spawn('taskkill', ['/pid', String(child.pid), '/t', '/f'], { windowsHide: true });
    else process.kill(-child.pid, 'SIGKILL');
  };
  let late = false;
  const timer = setTimeout(() => { late = true; stop(); }, opts.limitMs);
  opts.signal?.addEventListener('abort', stop, { once: true });
  // fail-open: a process that exits before reading its input reports why itself.
  child.stdin!.on('error', () => {});
  child.stdin!.end(opts.input ?? '');
  try {
    const code = await new Promise<number | null>((done, failed) => child.once('error', failed).once('close', done));
    opts.signal?.throwIfAborted();
    if (late) throw new Error('Codex took too long and was stopped.');
    return { code, out, err };
  } finally {
    clearTimeout(timer);
    opts.signal?.removeEventListener('abort', stop);
  }
}

/** True when Codex is installed and signed in with ChatGPT, not with an API key. */
export function codexReady(): Promise<boolean> {
  if (!checked || Date.now() - checked.at > 30_000) {
    checked = {
      at: Date.now(),
      ready: run(['login', 'status'], { limitMs: 15_000 })
        .then(result => result?.code === 0 && /using ChatGPT/i.test(result.out + result.err))
        // fail-open: a Codex that cannot be asked is offered as not available.
        .catch(() => false),
    };
  }
  return checked.ready;
}

export async function generateCodexImage(req: {
  prompt: string; aspectRatio?: string; referenceImages?: (string | Buffer)[]; signal?: AbortSignal;
}) {
  if (!await codexReady()) {
    throw new Error('Install Codex CLI and sign in to it with ChatGPT, then try again.');
  }
  const work = await mkdtemp(path.join(tmpdir(), 'rv-codex-'));
  try {
    const attached: string[] = [];
    for (const [index, image] of (req.referenceImages ?? []).entries()) {
      let source = await readCompatibleImage(image);
      if (typeof source === 'string') {
        const fetched = await downloadMediaOutput(source, { signal: req.signal });
        source = await readCompatibleImage(fetched.buffer);
      }
      if (typeof source === 'string') throw new Error('Cannot read source image.');
      const file = path.join(work, `reference-${index}.${source.format}`);
      await writeFile(file, source.bytes);
      attached.push('-i', file);
    }
    const ratio = req.aspectRatio && req.aspectRatio !== 'auto' ? `\nAspect ratio: ${req.aspectRatio}.` : '';
    const prompt = `$imagegen ${req.prompt}${ratio}${attached.length ? '\nUse the attached images as references.' : ''}
Generate exactly one image, then reply with one word. Do not run commands.`;
    // Read-only, and without the user's own settings, tools or hooks.
    const result = await run(['exec', ...attached, '--skip-git-repo-check', '--ignore-user-config',
      '--ignore-rules', '-s', 'read-only', '--json', '-'], {
      input: prompt, cwd: work, signal: req.signal, limitMs: LIMIT_MS,
    });
    if (!result) throw new Error('Codex CLI is not installed.');
    const events = result.out.split('\n').flatMap(line => {
      try {
        return [JSON.parse(line)];
      } catch {
        // fail-open: Codex prints the odd plain line between its JSON events.
        return [];
      }
    });
    const thread = events.find(event => event.type === 'thread.started')?.thread_id;
    const folder = thread && /^[\w-]+$/.test(thread) ? path.join(launcher.home(), 'generated_images', thread) : '';
    const made = folder ? await readdir(folder).catch(error => {
      if (error.code !== 'ENOENT') throw error;
      return [];
    }) : [];
    const image = made.find(name => name.endsWith('.png'));
    if (!image) throw noImage(events, result.err);
    const buffer = await readFile(path.join(folder, image));
    return { threadId: thread as string, output: { buffer, mimeType: 'image/png', extension: 'png' } };
  } finally {
    await rm(work, { recursive: true, force: true });
  }
}

/** Codex's own words for why nothing was made. The request is not repeated elsewhere. */
function noImage(events: any[], stderr: string): Error {
  const said = events.findLast(event => event.type === 'turn.failed' || event.type === 'error');
  const reply = events.findLast(event => event.item?.type === 'agent_message')?.item.text;
  const reason = String(said?.error?.message ?? said?.message ?? reply ?? stderr.trim().split('\n').at(-1) ?? '');
  return new Error(`Codex made no image. ${reason.slice(0, 300)}`.trim());
}

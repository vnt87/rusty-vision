import { posix, win32 } from 'node:path';
import { isMap, parseDocument } from 'yaml';
import type { AgentAdapter, AgentContext, FieldEdit, SwitchTarget } from '../types.ts';
import { ConfigIssue, detectCli, reason } from './opencode.ts';

const provider = 'opentv-go';

export function hermesRoot(ctx: Pick<AgentContext, 'platform' | 'home' | 'env'>) {
  const path = ctx.platform === 'win32' ? win32 : posix;
  const local = ctx.env.LOCALAPPDATA?.trim() || path.join(ctx.home, 'AppData', 'Local');
  // Match hermes_constants._platform_default_hermes_home. The sticky
  // active_profile marker and profiles directory share this root.
  const suffix = ctx.env.HERMES_DATA_DIR_SUFFIX ?? '';
  if (!ctx.env.HERMES_HOME?.trim() && /[\\/]/.test(suffix)) throw new ConfigIssue('Invalid Hermes directory suffix.');
  const override = ctx.env.HERMES_HOME?.trim();
  const expanded = override?.replace(/^~(?=$|[\\/])/, () => ctx.home);
  const home = path.normalize(expanded || (ctx.platform === 'win32'
    ? path.join(local, 'hermes' + suffix) : path.join(ctx.home, '.hermes' + suffix)));
  if (!path.isAbsolute(home)) throw new ConfigIssue('The Hermes config directory must be an absolute path.');

  // HERMES_HOME may already point directly at a named profile.
  const parent = path.basename(path.dirname(home));
  const pinned = (ctx.platform === 'win32' ? parent.toLowerCase() : parent) === 'profiles';
  return { home, path, marker: pinned ? undefined : path.join(home, 'active_profile') };
}

export function hermesProfile({ home, path }: ReturnType<typeof hermesRoot>, active?: string | null) {
  const profile = active?.trim().toLowerCase();
  const named = profile && profile !== 'default';
  if (named && !/^[a-z0-9][a-z0-9_-]{0,63}$/.test(profile)) throw new ConfigIssue('Invalid active Hermes profile name.');
  const dir = named ? path.join(home, 'profiles', profile) : home;
  const file = path.join(dir, 'config.yaml');
  return { home, dir, file, named };
}

export async function location(ctx: AgentContext) {
  const root = hermesRoot(ctx);
  const { home, dir, file, named } = hermesProfile(root, root.marker ? await ctx.readText(root.marker) : null);
  const notes = ['Only the active Hermes profile is switched; other profiles stay unchanged.'];
  if (named && !await ctx.exists(dir) && !await ctx.exists(file)) throw new ConfigIssue('The active Hermes profile does not exist.');
  return { file, home, notes };
}

async function config(ctx: AgentContext, file: string) {
  const doc = parseDocument(await ctx.readText(file) ?? '');
  if (doc.errors.length || (doc.contents && !isMap(doc.contents))) {
    throw new ConfigIssue('The Hermes config is not a valid YAML mapping.');
  }
  for (const path of [['model'], ['providers'], ['providers', provider], ['providers', provider, 'models']]) {
    if (doc.getIn(path) != null && !isMap(doc.getIn(path, true))) throw new ConfigIssue('The Hermes model and provider settings must be mappings.');
  }
  const version = doc.get('_config_version');
  if (typeof version === 'number' && version < 12) throw new ConfigIssue('Upgrade the Hermes config first so it can use providers.');
  return doc;
}

const obsolete = ['api', 'url', 'key_env', 'api_key_env', 'key_cmd'];

function fields(target: SwitchTarget): FieldEdit[] {
  const prefix = ['providers', provider];
  return [
    { path: [...prefix, 'enabled'], value: true },
    { path: [...prefix, 'default_model'], value: target.model },
    ...Array.from(new Set([...target.models, target.model]), id => ({
      path: [...prefix, 'models', id], value: {},
    })),
    ...obsolete.map(key => ({ path: [...prefix, key], value: undefined, secret: true })),
    { path: [...prefix, 'api_mode'], value: 'chat_completions' },
    { path: [...prefix, 'base_url'], value: target.linkBaseUrl.replace(/\/+$/, '') + '/v1' },
    { path: [...prefix, 'api_key'], value: target.apiKey, secret: true },
    { path: ['model', 'provider'], value: provider },
    { path: ['model', 'default'], value: target.model },
  ];
}

export const hermesAdapter: AgentAdapter = {
  id: 'hermes',
  displayName: 'Hermes',
  restartHint: 'Start a new Hermes session in the current profile to apply.',
  async detect(ctx) {
    const cli = await detectCli(ctx, 'hermes');
    try {
      const { file, home, notes } = await location(ctx);
      const installed = cli.installed || await ctx.exists(file) || await ctx.exists(home);
      const result = { ...cli, installed, configFiles: [file], notes };
      try {
        await config(ctx, file);
        return result;
      } catch (error) {
        return { ...result, unsupportedReason: reason(error, 'Cannot read the Hermes config.') };
      }
    } catch (error) {
      return { ...cli, configFiles: [], notes: [], unsupportedReason: reason(error, 'Cannot determine the active Hermes profile.') };
    }
  },
  async planEnable(ctx, target) {
    const { file } = await location(ctx);
    const doc = await config(ctx, file);
    const edits = fields(target).filter(({ path, value }) => {
      if (value === undefined) return doc.hasIn(path);
      // Existing model mappings may contain context limits and pricing.
      return path[2] !== 'models' || !isMap(doc.getIn(path, true));
    });
    return [{ file, format: 'yaml', private: true, edits }];
  },
  async verify(ctx, target) {
    try {
      const { file } = await location(ctx);
      const doc = await config(ctx, file);
      const problems = fields(target)
        .filter(({ path, value }) => {
          if (value === undefined) return doc.hasIn(path);
          if (path[2] === 'models') return !isMap(doc.getIn(path, true));
          return doc.getIn(path) !== value;
        })
        .map(({ path }) => path.join('.'));
      return { ok: !problems.length, problems };
    } catch {
      return { ok: false, problems: ['Cannot read or parse the Hermes config.'] };
    }
  },
};

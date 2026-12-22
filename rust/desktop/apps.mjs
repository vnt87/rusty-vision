// Finds the agent apps on this PC and connects them to RustyVision over MCP.
//   apps.mjs <dataDir> <connectionFile> list|connect|disconnect [app]
// Prints one JSON object. It runs with the user's own environment, because it
// edits their agent settings, and reuses the original's installer pieces.
import { existsSync } from 'node:fs';
import { readdir } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {
  defaultHostConfigPath, defaultHostSkillsDir, detectInstalledMcpHosts, listBundledSkills,
} from '../../server/mcp/hosts.ts';
import { change, InstallTransaction, pruneSkill, stageSkill } from '../../server/mcp/install-transaction.ts';
import { hasLocalChanges, inspectSkillTarget, skillDirectoryKey, skillFiles } from '../../server/mcp/skill-target.ts';
import { decode, hash, readBytes, withConfigLock } from '../../server/agent-models/engine/io.ts';
import { lookup, parseConfig, patch } from '../../server/agent-models/engine/patch.ts';
import { skillResourcesRoot } from '../../server/paths.ts';

const ENTRY = 'rustyvision';
const OWNER = 'rustyvision';
const TIMEOUT_SEC = 1200;
const APPS = [
  ['claude', 'Claude Code'],
  ['claude-desktop', 'Claude Desktop'],
  ['codex', 'Codex CLI'],
  ['cursor', 'Cursor'],
  ['vscode', 'VS Code'],
  ['agy', 'Antigravity'],
  ['opencode', 'OpenCode'],
  ['hermes', 'Hermes Agent'],
];

const [dataDir, connection, action, wanted] = process.argv.slice(2);
const env = process.env;
const userHome = env.HOME || env.USERPROFILE || os.homedir();
const appData = env.APPDATA || path.join(userHome, 'AppData', 'Roaming');
const localAppData = env.LOCALAPPDATA || path.join(userHome, 'AppData', 'Local');
/** Where the installer keeps its journal, and what marks a skill as ours. */
const home = path.join(path.resolve(dataDir), 'apps');
const bridge = path.join(import.meta.dirname, 'mcp-bridge.mjs');
const command = process.execPath;
const args = ['--experimental-strip-types', bridge, connection];

/** Claude Desktop from the Microsoft Store keeps its own copy of AppData. */
async function storeClaude() {
  const packages = path.join(localAppData, 'Packages');
  // fail-open: no Packages folder means no Store version.
  const names = await readdir(packages).catch(() => []);
  return names.filter(name => name.startsWith('Claude_')).map(name => path.join(packages, name));
}

async function vscodeInstalled(file) {
  const programs = [env.ProgramFiles, path.join(localAppData, 'Programs')].filter(Boolean);
  return existsSync(file) ||
    programs.some(dir => existsSync(path.join(dir, 'Microsoft VS Code', 'Code.exe'))) ||
    (env.PATH ?? env.Path ?? '').split(path.delimiter).filter(Boolean)
      .some(dir => existsSync(path.join(dir, 'code.cmd')));
}

async function locate(id, detected) {
  if (id === 'vscode') {
    const file = path.join(appData, 'Code', 'User', 'mcp.json');
    return { file, installed: await vscodeInstalled(file) };
  }
  let file = defaultHostConfigPath(id, env);
  let installed = detected.includes(id);
  if (id === 'claude-desktop') {
    const packages = await storeClaude();
    installed ||= packages.length > 0;
    if (!env.CLAUDE_DESKTOP_CONFIG_FILE && !env.CLAUDE_DESKTOP_CONFIG_DIR) {
      file = packages.map(dir => path.join(dir, 'LocalCache', 'Roaming', 'Claude', 'claude_desktop_config.json'))
        .find(candidate => existsSync(candidate)) ?? file;
    }
  }
  return { file: path.resolve(file), installed };
}

const format = id => id === 'codex' ? 'toml' : id === 'hermes' ? 'yaml' :
  id === 'opencode' || id === 'vscode' ? 'jsonc' : 'json';
const section = id => id === 'opencode' ? 'mcp' : id === 'vscode' ? 'servers' :
  id === 'codex' || id === 'hermes' ? 'mcp_servers' : 'mcpServers';

function newEntry(id) {
  if (id === 'opencode') return { type: 'local', command: [command, ...args], enabled: true };
  return {
    ...(id === 'claude' || id === 'vscode' ? { type: 'stdio' } : {}),
    command,
    args,
    ...(id === 'codex' ? { tool_timeout_sec: TIMEOUT_SEC } : {}),
    ...(id === 'agy' ? { timeoutSeconds: TIMEOUT_SEC } : {}),
  };
}

/** The settings file and the entry in it that carries our name. */
async function document(id, file) {
  const before = await readBytes(file);
  const text = decode(before);
  const root = parseConfig(format(id), text);
  const container = lookup(root, [section(id)]);
  if ([root, container].some(v => v != null && (typeof v !== 'object' || Array.isArray(v)))) {
    throw new Error('Unexpected settings structure');
  }
  return { before, text, entry: lookup(root, [section(id), ENTRY]) };
}

function statusOf(id, entry) {
  if (entry === undefined) return 'not_connected';
  const found = id === 'opencode' ? entry?.command : [entry?.command, ...(entry?.args ?? [])];
  if (!Array.isArray(found) ||
      !found.some(part => typeof part === 'string' && path.basename(part) === 'mcp-bridge.mjs')) {
    return 'conflict';
  }
  return JSON.stringify(found) === JSON.stringify([command, ...args]) ? 'connected' : 'needs_update';
}

const ours = status => status === 'connected' || status === 'needs_update';

async function list() {
  const detected = detectInstalledMcpHosts({ env });
  return Promise.all(APPS.map(async ([id, name]) => {
    const app = { id, name, path: '', detected: false, status: 'not_connected' };
    try {
      const { file, installed } = await locate(id, detected);
      app.path = file;
      app.detected = installed;
      if (installed) app.status = statusOf(id, (await document(id, file)).entry);
    } catch (error) {
      app.detected ||= detected.includes(id);
      app.status = 'error';
      app.error = error.message;
    }
    return app;
  }));
}

const isOurSkill = marker =>
  typeof marker === 'object' && marker?.managedBy === OWNER && marker.installHome === home;

async function skillChanges(id) {
  const changes = [];
  let skipped = 0;
  const source = path.join(skillResourcesRoot(), 'skills');
  for (const name of await listBundledSkills()) {
    const target = path.join(defaultHostSkillsDir(id, env), name);
    const marker = await inspectSkillTarget(target);
    const free = marker === 'missing' ||
      (isOurSkill(marker) && !await hasLocalChanges(target, marker)) ||
      (marker === null && (await skillFiles(target)).length === 0);
    if (!free) {
      skipped++;
      continue;
    }
    changes.push(...await stageSkill(path.join(source, name), target,
      { managedBy: OWNER, installHome: home, updatedAt: new Date().toISOString() }));
  }
  return { changes, skipped };
}

/** Only files we wrote and nobody edited since, plus our own markers. */
async function skillRemovals(dir) {
  const changes = [];
  const folders = [];
  // fail-open: a skills folder that is gone or unreadable has nothing of ours to remove.
  for (const entry of await readdir(dir, { withFileTypes: true }).catch(() => [])) {
    if (!entry.isDirectory()) continue;
    const folder = path.join(dir, entry.name);
    const marker = await inspectSkillTarget(folder);
    if (!isOurSkill(marker)) continue;
    for (const file of await skillFiles(folder)) {
      const relative = path.relative(folder, file);
      const removal = await change(file, null);
      if (relative !== 'opentv-install.json' &&
          (!removal.before || marker.files?.[relative] !== hash(removal.before))) continue;
      changes.push(removal);
    }
    folders.push(folder);
  }
  return { changes, folders };
}

async function connect(app, tx) {
  const { before, text, entry } = await document(app.id, app.path);
  const status = statusOf(app.id, entry);
  if (status === 'conflict') throw new Error(`${app.path} already has its own "${ENTRY}" entry`);
  const field = [section(app.id), ENTRY];
  // An entry of ours keeps whatever else the user put in it.
  const edits = status === 'not_connected' ? [{ path: field, value: newEntry(app.id) }]
    : app.id === 'opencode' ? [{ path: [...field, 'command'], value: [command, ...args] }]
      : [{ path: [...field, 'command'], value: command }, { path: [...field, 'args'], value: args }];
  const skills = await skillChanges(app.id);
  await tx.apply([{ file: app.path, before, after: patch(format(app.id), text, edits) }, ...skills.changes]);
  return skills.skipped;
}

async function disconnect(app, apps, tx) {
  const { before, text, entry } = await document(app.id, app.path);
  if (!ours(statusOf(app.id, entry))) return 0;
  const changes = [{ file: app.path, before, after: patch(format(app.id), text, [
    { path: [section(app.id), ENTRY], value: undefined },
  ]) }];
  const dir = defaultHostSkillsDir(app.id, env);
  const shared = apps.some(other => other.id !== app.id && ours(other.status) &&
    skillDirectoryKey(defaultHostSkillsDir(other.id, env)) === skillDirectoryKey(dir));
  const skills = shared ? { changes: [], folders: [] } : await skillRemovals(dir);
  await tx.apply([...changes, ...skills.changes]);
  for (const folder of skills.folders) await pruneSkill(folder);
  return 0;
}

async function run() {
  if (action === 'list') return { apps: await list() };
  if (action !== 'connect' && action !== 'disconnect') throw new Error(`Unknown action: ${action}`);
  const skipped = await withConfigLock(home, async () => {
    const tx = new InstallTransaction(home);
    await tx.load();
    const apps = await list();
    const app = apps.find(item => item.id === wanted && item.detected);
    if (!app) throw new Error(`Not installed: ${wanted}`);
    return action === 'connect' ? connect(app, tx) : disconnect(app, apps, tx);
  });
  return { apps: await list(), skipped };
}

try {
  process.stdout.write(JSON.stringify(await run()));
} catch (error) {
  process.stdout.write(JSON.stringify({ error: error.message }));
  process.exitCode = 1;
}

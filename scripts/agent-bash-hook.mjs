// Claude Code's pre-bash hook. od-harness refuses every push to `main`, which
// suits the upstream repository. This fork's `main` may be pushed to: a plain
// push to it is let through, and every other command goes to od-harness. For an
// allowed push od-harness is shown `true` instead, so that it still records the
// state of its protected files before the command runs.
import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const FORK = /github\.com[/:]vnt87\/rusty-vision(\.git)?$/;
/** Nothing but the push itself, optionally with its output trimmed: no force, no other ref, no second command. */
const PUSH = /^git push( -u)? origin main( 2>&1)?( \| tail -(n )?\d+)?$/;

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const input = readFileSync(0, 'utf8');

function pushesTheFork() {
  const { tool_input: tool, cwd } = JSON.parse(input);
  if (!PUSH.test(tool?.command?.trim() ?? '')) return false;
  // Every address `origin` pushes to must be the fork.
  const urls = execFileSync('git', ['remote', 'get-url', '--push', '--all', 'origin'], { cwd, encoding: 'utf8' });
  return urls.trim().split('\n').every(url => FORK.test(url.trim()));
}

let hook;
try {
  hook = createRequire(path.join(root, 'package.json')).resolve('@opendesignai/harness/hook');
} catch (error) {
  if (error.code !== 'MODULE_NOT_FOUND') throw error;
  process.stdout.write(JSON.stringify({ systemMessage: 'od-harness is not installed. Hooks are inactive. Run npm ci.' }) + '\n');
}
if (hook) {
  const payload = pushesTheFork()
    ? JSON.stringify({ ...JSON.parse(input), tool_input: { command: 'true' } })
    : input;
  const run = `import(${JSON.stringify(pathToFileURL(hook).href)}).then(h => h.runHook('cc', 'pre-bash'))`;
  const child = spawnSync(process.execPath, ['-e', run], { input: payload, stdio: ['pipe', 'inherit', 'inherit'] });
  process.exitCode = child.status ?? 2;
}

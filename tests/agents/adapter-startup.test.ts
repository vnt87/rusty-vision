import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import test from 'node:test';

test('local CLI adapters load once on demand and a failed load rejects all callers', { timeout: 15_000 }, async t => {
  const unavailable = new Error('CLI adapters unavailable');
  let attempts = 0;
  let blocked = true;
  const hooks = registerHooks({
    resolve(specifier, context, next) {
      if (blocked && specifier.endsWith('/adapters.ts')) {
        attempts++;
        throw unavailable;
      }
      return next(specifier, context);
    },
  });
  t.after(() => hooks.deregister());

  await import('../../server/index.ts');
  const { generateLocalAgentText, setLocalAgentBinaryResolverForTests } =
    await import('../../server/providers/local-agent-text.ts');
  const { loadAgentAdapters } = await import('../../server/agents/load-adapters.ts');
  assert.equal(attempts, 0);

  setLocalAgentBinaryResolverForTests(() => 'unused');
  t.after(() => setLocalAgentBinaryResolverForTests(null));
  const generate = () => generateLocalAgentText({
    agentId: 'codex', messages: [{ role: 'user', content: 'hello' }],
  });
  await Promise.all([generate(), generate()].map(request =>
    assert.rejects(request, error => error === unavailable)));
  assert.equal(attempts, 1);

  blocked = false;
  const first = loadAgentAdapters();
  assert.equal(loadAgentAdapters(), first);
  assert.equal(typeof (await first).runCodexTurnAdapter, 'function');
});

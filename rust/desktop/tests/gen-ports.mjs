// Regenerates ports.json from the original rules:
//   node --experimental-strip-types rust/desktop/tests/gen-ports.mjs
import { writeFileSync } from 'node:fs';
import { canConnectPorts, canNodesConnect } from '../../../shared/canvas-ports.ts';

const kinds = ['text', 'image', 'video', 'audio', 'script', 'director'];
const answers = {};
for (const source of kinds) {
  for (const target of kinds) {
    const result = canConnectPorts(source, null, target, null);
    answers[`${source}-${target}`] = canNodesConnect(source, target) && result.valid
      ? `${result.resolvedSourceHandle}>${result.resolvedTargetHandle}` : null;
  }
}
writeFileSync(new URL('./ports.json', import.meta.url), JSON.stringify(answers, null, 2) + '\n');

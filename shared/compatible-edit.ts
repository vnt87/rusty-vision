import copy from './compatible-edit.json' with { type: 'json' };
import type { ModelDescriptor } from './types.ts';

export const editCopy = copy;

// Only the resolved protocol is authoritative. An unknown alias can claim edits
// in /models without having a sender configured for it.
export function editFailure(model: ModelDescriptor): { code: keyof typeof copy['en-US'] } {
  const info = model.compatible;
  const declared = info?.declared;
  if (declared?.supportsImageEdits === false || declared?.supportsReferenceImages === false ||
      declared?.maxInputImages === 0 || info?.protocol === 'ark-images') return { code: 'editing_unsupported' };
  if (info?.source === 'manual' || info?.source === 'known' || info?.protocol?.startsWith('openai-images-edit')) {
    return { code: 'missing_endpoint' };
  }
  return { code: 'unconfirmed' };
}

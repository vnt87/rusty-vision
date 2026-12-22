import { localH3Model } from './local-video-models.ts';
import { isArkProvider } from '../../shared/compatible-provider.ts';
import type { MediaRequest } from '../../shared/media-model.ts';
import { findCuratedModel } from '../../shared/model-presets.ts';
import { canonicalizeVideoMode } from '../../shared/model-capabilities.ts';
import { NodeValidationError } from '../../shared/node-validation.ts';
import { ModelUnavailableError } from './errors.ts';
import type { ProviderService } from './store.ts';
import type { CanvasNode, ProviderConfig } from '../../shared/types.ts';

export { matchMedia, type MediaRequest } from '../../shared/media-model.ts';

export function mediaRequest(providers: ProviderConfig[], modality: string, model?: string, providerId?: string): MediaRequest | undefined {
  const compatible = (id: string) => isArkProvider(id, '') || providers.some(p => p.kind === 'openai-compatible' && p.id === id);
  const raw = typeof model === 'string' ? model.trim() : '';
  if (!raw && !(modality === 'audio' && providerId && compatible(providerId))) return;
  // Graph reports also call this classifier with offline provider placeholders.
  // Leave binding validation to the resolver and keep explicit compatible routes.
  if (localH3Model(raw) && (!providerId || !compatible(providerId))) return;
  const slash = raw.indexOf('/');
  const first = slash > 0 ? raw.slice(0, slash) : '';
  const prefix = first && compatible(first) ? first : undefined;
  if (!providerId || !compatible(providerId)) {
    if (providerId && providerId !== 'atlascloud' && providerId !== 'opendesign-account' && !prefix) return;
    if (findCuratedModel(raw)?.modality === modality || /^(local\/|opendesign:|fal:|wavespeed:)/.test(raw)) return;
  }
  return { model: raw, providerId, prefix };
}

export function missingMediaModel(providerId: string | undefined, modality: string, model: string) {
  const provider = providerId ? `Provider "${providerId}"` : 'The current catalog';
  if (modality === 'audio') return `${provider} has no available TTS model${model ? ` for "${model}"` : ''}. Choose a model that supports TTS.`;
  return `${provider} does not support ${modality} model "${model}". Choose an available model on that channel.`;
}

// Pinned channels need no catalog lookup. An unqualified alias can also belong to AtlasCloud or OpenDesign.
export async function usesCompatibleVideo(service: ProviderService, { data }: CanvasNode) {
  if (data.providerId === 'opendesign-account' || data.providerId === 'atlascloud') return false;
  if (!data.providerId && data.model?.trim().startsWith('opendesign:')) return false;
  const providers = await service.listProviders();
  const compatible = providers.filter(p => p.enabled && p.kind === 'openai-compatible');
  if (data.providerId) return compatible.some(p => p.id === data.providerId);
  const request = mediaRequest(providers, 'video', data.model);
  if (!request || !compatible.length) return false;
  const select = await service.mediaCatalog([request]);
  return select('video', request).entry?.providerKind === 'openai-compatible';
}

export function videoBindingError(error: unknown, data: CanvasNode['data'], compatible: ProviderConfig[]): never {
  if (error instanceof ModelUnavailableError && canonicalizeVideoMode(data.mode) === 'video-to-video' &&
      compatible.some(p => p.id === data.providerId || (!data.providerId && data.model?.trim().startsWith(p.id + '/')))) {
    throw new NodeValidationError(error.message);
  }
  throw error;
}

import { compatibleFailureCopy, compatibleFailureMessage } from './compatible-failure.ts';
import type { ModelAdvice } from './model-alternatives.ts';
import modelAdviceCopy from './model-advice.json' with { type: 'json' };
export { modelAdviceCopy };

export function formatModelAdvice(copy: typeof modelAdviceCopy['en-US'], { failure, alternatives }: ModelAdvice, providerId: string, reason: string) {
  const target = alternatives?.[0];
  if (!target) return reason;
  if (failure.code === 'editing_unsupported' && providerId !== target.providerId) reason = copy.editing_unsupported;
  const suggestion = copy.suggestion.replace(/\{(name|model)\}/g, (_, key) =>
    key === 'model' ? target.displayName : target.providerName);
  const parts = [reason, suggestion];
  if (providerId !== target.providerId) parts.push(copy[target.billing].replace('{name}', () => target.providerName));
  return parts.join(copy.separator);
}

export function bilingualModelAdvice(advice: ModelAdvice, provider: { id: string; name: string }) {
  return (['en-US', 'vi-VN'] as const).map(locale => formatModelAdvice(modelAdviceCopy[locale], advice, provider.id,
    compatibleFailureMessage(advice.failure, compatibleFailureCopy[locale], provider.name || provider.id))).join(' ');
}

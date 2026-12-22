import { RemakeError } from './url-ingest.ts';

// Provider errors may contain prompts, signed URLs and credentials. Return only
// fixed messages and log a task reference for support, never the upstream body.
export function portraitError(error: unknown): RemakeError {
  const e = error instanceof Error ? error as Error & { status?: number } : undefined;
  const msg = e?.message ?? '';
  const status = e?.status ?? Number(msg.match(/\bHTTP (\d{3})\b/)?.[1]);
  const fail = (kind: string, message: string, http: RemakeError['status'] = 502) =>
    new RemakeError(http, 'PORTRAIT_' + kind, message);
  if (/failed to download|download failed|without assets/i.test(msg)) {
    return fail('DOWNLOAD', 'The image job finished but the picture could not be fetched. Check the generation history first to avoid generating it twice.');
  }
  if (status === 401 || /not signed in|invalid_token|auth_expired/i.test(msg)) {
    return fail('AUTH', 'The image service login expired. Sign in again or check authorisation in Settings.');
  }
  if (status === 402 || /insufficient[_ ](balance|credits|funds)/i.test(msg)) {
    return fail('BALANCE', 'The account balance is too low. Check the available credit of the image account.');
  }
  if (/content[_ -]?(policy|filter|moderation)|safety[_ -]?(check|filter|violation)|moderation_blocked/i.test(msg)) {
    return fail('CONTENT', 'This portrait did not pass content moderation. Check the character description and visual style.', 422);
  }
  if (status === 429 || /concurrency_limit|rate_limit|too_many_requests/i.test(msg)) {
    return fail('BUSY', 'Too many image requests. Wait for other tasks to finish and try again.', 429);
  }
  if (status === 403 || /tier_(model_not_entitled|limit_exceeded)/i.test(msg)) {
    return fail('ACCESS', 'This account may not use this image model. Check the workspace or choose another model.', 422);
  }
  if (e?.name === 'ModelUnavailableError' || e?.name === 'NoAccountModelError' ||
      /unknown or unavailable model|model_not_found|invalid model modality|no enabled provider/i.test(msg)) {
    return fail('MODEL', 'The selected model cannot make a portrait right now. Choose a text-to-image model.', 422);
  }
  if (e?.name === 'MissingProviderCredentialsError' || /missing api key|no provider is enabled/i.test(msg)) {
    return fail('CONFIG', 'The image service is disabled or not authorised. Check model providers in Settings.', 422);
  }
  if (/output profile|aspect_ratio|unsupported resolution/i.test(msg)) {
    return fail('PROFILE', 'This model does not support the portrait ratio or resolution. Choose another image model.', 422);
  }
  if (status === 400 || status === 422) {
    return fail('INPUT', 'The image service rejected the request. Check the character description or choose another model.', 422);
  }
  if (status === 504 || status === 408 || e?.name === 'TimeoutError' || /timed? ?out|ETIMEDOUT/i.test(msg)) {
    return fail('TIMEOUT', 'Timed out waiting for the portrait; the job may still be running. Check the generation history first to avoid generating it twice.', 504);
  }
  if (/fetch failed|network|ECONN|ENOTFOUND/i.test(msg)) {
    return fail('NETWORK', 'The connection to the image service dropped and the result is unknown. Check the generation history first to avoid generating it twice.');
  }
  if (/task (failed|expired|cancelled|canceled)|provider_error/i.test(msg)) {
    return fail('TASK', 'The image service accepted the job but did not finish the portrait. Retry this character or choose another model.');
  }
  if (status >= 500) return fail('PROVIDER', 'The image service is temporarily unavailable. Retry later or choose another model.');
  return fail('FAILED', 'No usable portrait was returned. Choose another image model or upload a reference image.');
}

export function reportPortraitFailure(error: unknown): never {
  const failure = portraitError(error);
  const task = error instanceof Error && error.message.match(/\(task_id=([\w-]{6,120})\)$/)?.[1];
  console.warn('[remake] cast', failure.code, task ? 'task_id=' + task : '');
  throw failure;
}

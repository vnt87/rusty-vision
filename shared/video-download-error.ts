import videoErrorCopy from './video-error-copy.json' with { type: 'json' };

export { isOpenDesignVideoDownloadError } from './video-download-phase.ts';

const VIDEO_DOWNLOAD_AUTH_RE = /\bHTTP\s*401\b|session[_\s]*expired|auth[_\s]*expired/i;

export function isOpenDesignVideoDownloadAuthExpiredMessage(value: string): boolean {
  return VIDEO_DOWNLOAD_AUTH_RE.test(value);
}

const localeForBoolean = { false: 'en-US', true: 'vi-VN' } as const;

export function videoDownloadFailureMessage(locale: string | boolean): string {
  const key = typeof locale === 'boolean' ? localeForBoolean[String(locale) as 'false' | 'true'] : locale;
  const messages = videoErrorCopy.videoDownloadFailed as Record<string, string>;
  return messages[key] ?? messages['en-US'];
}

export function videoDownloadAdaptRecoveryMessage(locale: string | boolean): string {
  const key = typeof locale === 'boolean' ? localeForBoolean[String(locale) as 'false' | 'true'] : locale;
  const messages = videoErrorCopy.videoDownloadAdaptRecovery as Record<string, string>;
  return messages[key] ?? messages['en-US'];
}

export function videoDownloadAuthExpiredMessage(locale: string | boolean): string {
  const key = typeof locale === 'boolean' ? localeForBoolean[String(locale) as 'false' | 'true'] : locale;
  const messages = videoErrorCopy.videoDownloadAuthExpired as Record<string, string>;
  return messages[key] ?? messages['en-US'];
}

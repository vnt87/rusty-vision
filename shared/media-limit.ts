import h3Copy from './local-h3-copy.json' with { type: 'json' };
import dshTextErrors from './dsh-text-errors.json' with { type: 'json' };

export type MediaLimit = 'video_concurrency_limit_exceeded' | 'tier_limit_exceeded' | 'rate_limited';

// Keep credit parsing out of the mounted app's initial toast handling code.
export { extractRequiredCredits, requiredCreditsLabel } from './required-credits.ts';

export function mediaLimitMessage(code: string | undefined, vi: boolean) {
  switch (code) {
    case 'video_concurrency_limit_exceeded':
      return vi ? 'Không gian làm việc đã đạt giới hạn video chạy song song; lần này không trừ phí. Hãy đợi video đang chạy xong rồi thử lại.'
        : 'Workspace video limit reached. Wait for a running video to finish, then retry. No charge.';
    case 'insufficient_balance':
      return vi ? 'Không gian làm việc không đủ số dư; lần này không trừ phí.' : 'Insufficient workspace credits. No charge.';
    case 'tier_limit_exceeded':
      return vi ? 'Gói của không gian làm việc không gồm mô hình này; lần này không trừ phí.' : 'This workspace plan does not include this model. No charge.';
    case 'rate_limited':
      return vi ? 'Yêu cầu quá dồn dập, vui lòng thử lại sau.' : 'Too many requests. Try again later.';
    case 'CANVAS_REVISION_CONFLICT':
      return vi ? 'Canvas vừa có thay đổi mới nên thao tác này chưa có hiệu lực. Đã cập nhật canvas mới nhất cho bạn, hãy thử lại.'
        : 'The canvas just changed, so this action was not applied. Updated to the latest canvas — please try again.';
  }
}

const CANVAS_REVISION_CONFLICT_RE = /\bCanvas revision conflict\b/i;

// Older canvases contain a machine-specific directory and developer script.
export function localH3WeightMessage(message: string, vi: boolean) {
  const engine = /h3-ncnn-vulkan (?:weights not found|binary connected, but model weights)/i.test(message)
    ? 'Vulkan'
    : /Verify FL2VA weights in Local H3 settings|h3\.c binary connected, but model weights/i.test(message)
      ? 'Metal' : undefined;
  if (!engine) return;
  return h3Copy.weights[vi ? 'vi' : 'en'].replace('{engine}', engine);
}

export function sanitizeUserErrorMessage(message: string | undefined, vi: boolean): string | undefined {
  if (!message) return message;
  const weights = localH3WeightMessage(message, vi);
  if (weights) return weights;
  // Canvas workflows persist the message without the agent error code.
  if (vi) {
    for (const copy of Object.values(dshTextErrors)) {
      if (message === copy['en-US']) return copy['vi-VN'];
    }
  }
  if (CANVAS_REVISION_CONFLICT_RE.test(message)) {
    return mediaLimitMessage('CANVAS_REVISION_CONFLICT', vi);
  }
  return message;
}

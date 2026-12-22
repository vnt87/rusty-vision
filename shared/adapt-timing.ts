import { getAllowedDurations, pickClosestDuration } from './model-capabilities.ts';
import type { ModelDescriptor } from './types.ts';

// Draft validation boundary. Model permissions still come from the live catalog.
export const MAX_EPISODE_SEC = 60;
export const MAX_SHOT_SEC = MAX_EPISODE_SEC;
export function runtimeSec(shots: { durationSec: number }[]): number {
  return shots.reduce((sum, s) => sum + s.durationSec, 0);
}

export function episodeLimitWarning(seconds: number): string {
  return seconds > MAX_EPISODE_SEC
    ? 'Theo mô hình hiện tại cần khoảng ' + Math.ceil(seconds) + ' giây, mỗi tập tối đa ' + MAX_EPISODE_SEC + ' giây. Hãy rút ngắn cảnh quay, gọn lời thoại hoặc đổi sang mô hình hỗ trợ thời lượng ngắn hơn.'
    : '';
}

export function shootingDurations(model?: ModelDescriptor): number[] {
  // getAllowedDurations has generic editor defaults. Don't advertise those as
  // entitlements when a provider hasn't published its duration list.
  if (model?.available === false || !model?.capabilities?.durations?.length) return [];
  return getAllowedDurations(model).filter(n => n <= MAX_SHOT_SEC);
}

export function durationLabel(options: number[]): string {
  if (!options.length) return '';
  const continuous = options.length > 1 && options.every((n, i) => n === options[0] + i);
  return (continuous ? options[0] + '–' + options.at(-1) : options.join('/')) + ' giây';
}

// A pacing estimate, not a TTS measurement. Count words for Latin dialogue so
// that a name or an English line isn't timed as individual Chinese characters.
export function speechSeconds(dialogue: string): number {
  const words = dialogue.match(/\p{Script=Latin}+(?:['’]\p{Script=Latin}+)*/gu) ?? [];
  const other = dialogue.replace(/\p{Script=Latin}+/gu, '').match(/[\p{L}\p{N}]/gu) ?? [];
  return Math.ceil(words.length / 2.5 + other.length / 4);
}

export interface ShotTimingInput {
  durationSec: number;
  dialogue: string;
  lines?: { text: string }[];
  // Present only on compiled shots whose duration changed. A second model
  // switch must start from the draft, not from the last model's clipped value.
  requestedDurationSec?: number;
}

export function planShotTiming(shot: ShotTimingInput, model?: ModelDescriptor) {
  const allowed = shootingDurations(model);
  const requested = shot.requestedDurationSec ?? shot.durationSec;
  const speechSec = speechSeconds(shot.lines ? shot.dialogue.replace(/^[^:\n]+:/gm, '') : shot.dialogue);
  if (shot.lines && allowed.includes(requested)) return { durationSec: requested, speechSec, requested };
  const fits = allowed.filter(n => n >= speechSec);
  const durationSec = fits.length
    ? pickClosestDuration(fits, requested)
    : allowed.at(-1) ?? requested;
  return { durationSec, speechSec, requested };
}

export function timingNote({ durationSec, speechSec, requested }: ReturnType<typeof planShotTiming>) {
  if (speechSec > durationSec) return `Lời thoại cần khoảng ${speechSec} giây, cảnh này chỉ có ${durationSec} giây. Nên gọn lời thoại hoặc đổi mô hình dài hơn.`;
  if (durationSec < requested) return `Dự kiến ${requested} giây, đã chỉnh còn ${durationSec} giây theo mức của mô hình. Có thể đổi mô hình để giữ thời gian hành động.`;
  if (durationSec > requested) return `Đã chỉnh từ ${requested} giây thành ${durationSec} giây theo ${speechSec > requested ? 'độ dài lời thoại' : 'mức của mô hình'}.`;
  return '';
}

export function draftTimingDirection(model?: ModelDescriptor) {
  const options = shootingDurations(model);
  const limit = options.length
    ? `Pick each shot's durationSec only from these values in seconds: ${options.join(', ')}.`
    : 'Estimate each shot\'s durationSec from the length of the performance; the model\'s duration steps are checked when filming starts.';
  return limit + 'Allot time by action difficulty and dialogue: short reactions can be short, continuous actions need enough time to finish; avoid equal-length shots or deliberately filling the maximum. Estimate dialogue at about 3 words per second and leave time for pauses and reactions. If over time, trim dialogue first or split action and reaction into separate shots, keeping cause and effect.';
}

// Prefer a real dialogue exchange with room for a physical response. An absent
// duration list is not evidence that a provider can shoot long scenes.
export function supportsSceneTakes(model?: ModelDescriptor): boolean {
  return supportsTimedTakes(model) && shootingDurations(model).some(sec => sec >= 10);
}

export function supportsTimedTakes(model?: ModelDescriptor): boolean {
  return model?.modality === 'video' && model.available !== false && model.supportsAudioOutput === true &&
    Boolean(model.supportedModes?.some(m => m.replaceAll('_', '-') === 'text-to-video')) &&
    shootingDurations(model).length > 0;
}

export function preferredSceneModel(models: ModelDescriptor[]): ModelDescriptor | undefined {
  const eligible = models.filter(supportsSceneTakes);
  // Prefer a sound model with reference support and a transferable duration
  // range. The writer can still use any catalog model explicitly chosen.
  for (const id of ['wan-2.7', 'doubao-seedance-2-5-260628', 'doubao-seedance-2-5-flash-261115']) {
    const match = eligible.find(m => m.id === 'opendesign:' + id);
    if (match) return match;
  }
  return eligible.sort((a, b) => Math.max(...shootingDurations(b)) - Math.max(...shootingDurations(a)))[0];
}

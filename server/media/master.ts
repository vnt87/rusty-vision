// Finishing an export's sound: music that dips under a voiceover and fades out,
// and one loudness for every film.
import { runCommand } from '../child-processes.ts';

/** Where online players expect a film. The peak target leaves room for the AAC encoder. */
const LOUDNESS = 'loudnorm=I=-14:TP=-1.5:LRA=20';
export const MUSIC_FADE_SECONDS = 1.5;

export interface MixTrack {
  /** A filter graph label such as `[a1]`. */
  label: string;
  role?: 'voiceover' | 'bgm' | 'sfx';
}

/** Filters that add `tracks` to the clips' own sound and end as `[aout]`. */
export function mixGraph(tracks: MixTrack[], duration: number, duck: boolean): string[] {
  const filters: string[] = [];
  const music = duck ? tracks.filter(t => t.role === 'bgm') : [];
  const voices = duck ? tracks.filter(t => t.role === 'voiceover') : [];
  let inputs = tracks.map(t => t.label);

  if (music.length && voices.length) {
    // Each voice is heard once and also steers the music's level.
    for (const [i, voice] of voices.entries()) filters.push(`${voice.label}asplit=2[heard${i}][key${i}]`);
    const keys = voices.map((_, i) => `[key${i}]`).join('');
    // Padded so the music does not stop where the last line ends.
    filters.push(`${keys}amix=inputs=${voices.length}:normalize=0,apad=whole_dur=${duration}[key]`);
    filters.push(`${music.map(t => t.label).join('')}amix=inputs=${music.length}:normalize=0[music]`);
    filters.push('[music][key]sidechaincompress=threshold=0.03:ratio=6:attack=20:release=400[ducked]');
    inputs = [
      ...tracks.filter(t => t.role !== 'bgm' && t.role !== 'voiceover').map(t => t.label),
      ...voices.map((_, i) => `[heard${i}]`),
      '[ducked]',
    ];
  }

  filters.push(
    `[0:a]${inputs.join('')}amix=inputs=${inputs.length + 1}:duration=first:dropout_transition=2:normalize=0,atrim=end=${duration}[aout]`,
  );
  return filters;
}

/**
 * Writes `input` to `output` at the target loudness, leaving the picture as it
 * is. Returns false, writing nothing, when the film is silent.
 */
export async function levelLoudness(ffmpeg: string, input: string, output: string, signal?: AbortSignal): Promise<boolean> {
  const run = async (args: string[]) =>
    (await runCommand(ffmpeg, ['-hide_banner', '-nostats', '-y', '-i', input, ...args], {
      signal, timeout: 300_000, maxBuffer: 16 * 1024 * 1024,
    })).stderr;

  const report = await run(['-vn', '-map', '0:a:0', '-af', `${LOUDNESS}:print_format=json`, '-f', 'null', '-']);
  const json = /\{[^{}]*"input_i"[^{}]*\}/.exec(report)?.[0];
  if (!json) throw new Error('FFmpeg did not report the loudness of the film');
  const measured = JSON.parse(json) as Record<string, string>;
  const values = [measured.input_i, measured.input_tp, measured.input_lra, measured.input_thresh, measured.target_offset].map(Number);
  // Silence measures as -inf.
  if (!values.every(Number.isFinite) || values[0] < -70) return false;
  const [i, tp, lra, thresh, offset] = values;

  await run([
    '-map', '0:v:0', '-map', '0:a:0',
    '-c:v', 'copy',
    '-af', `${LOUDNESS}:measured_I=${i}:measured_TP=${tp}:measured_LRA=${lra}:measured_thresh=${thresh}:offset=${offset}:linear=true`,
    '-c:a', 'aac', '-b:a', '192k', '-ar', '44100', '-ac', '2',
    '-movflags', '+faststart',
    output,
  ]);
  return true;
}

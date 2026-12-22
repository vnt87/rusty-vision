// What a viewer would notice in a finished film: black or still stretches,
// sound that is too quiet, too loud or clipping, and a sheet of its frames.
// The findings are places to look, not a pass or fail.
import { createHash } from 'node:crypto';
import { mkdir, stat } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { runCommand } from '../child-processes.ts';
import { probeMedia, resolveMediaBinaries } from './ffmpeg.ts';

const BLACK_SECONDS = 0.5;
const STILL_SECONDS = 1.5;
/** A film may hold its closing picture this long. */
const ENDING_SECONDS = 1.5;
const [QUIETEST_LUFS, LOUDEST_LUFS] = [-16, -13];
const PEAK_DB = -1;

export interface FilmWarning {
  kind: 'black-start' | 'black' | 'still' | 'no-sound' | 'quiet' | 'loud' | 'peak';
  /** Seconds, for a stretch of the picture. */
  from?: number;
  to?: number;
  /** LUFS for `quiet` and `loud`, dBTP for `peak`. */
  value?: number;
}

export interface FilmReport {
  durationSec: number;
  /** A picture of 36 evenly spaced frames, outside any project. */
  sheetPath: string;
  loudnessLufs?: number;
  truePeakDb?: number;
  warnings: FilmWarning[];
}

const round = (seconds: number) => Math.round(seconds * 100) / 100;

export async function checkFilm(file: string, signal?: AbortSignal): Promise<FilmReport> {
  const { ffmpeg } = await resolveMediaBinaries();
  if (!ffmpeg) throw new Error('ffmpeg binary not found; set FFMPEG_PATH or install ffmpeg');
  const probe = await probeMedia(file, signal);
  if (!probe.hasVideo) throw new Error('Only a video can be checked');
  const duration = probe.videoDurationSec ?? probe.durationSec;
  if (!(duration > 0)) throw new Error('The video has no length');

  const run = async (args: string[]) =>
    (await runCommand(ffmpeg, ['-hide_banner', '-nostats', '-y', ...args], {
      signal, timeout: 300_000, maxBuffer: 16 * 1024 * 1024,
    })).stderr;

  const info = await stat(file);
  const directory = path.join(os.tmpdir(), 'rustyvision-checks');
  await mkdir(directory, { recursive: true });
  const key = createHash('sha256').update(`${path.resolve(file)}\n${info.mtimeMs}\n${info.size}`).digest('hex').slice(0, 24);
  const sheetPath = path.join(directory, `${key}.jpg`);
  await run(['-i', file, '-an', '-vf',
    `fps=36/${duration}:round=up,scale=320:320:force_original_aspect_ratio=decrease,tile=6x6:padding=4`,
    '-frames:v', '1', sheetPath]);

  const report = await run(['-i', file,
    '-vf', `blackdetect=d=0.04:pix_th=0.10,freezedetect=n=-60dB:d=${STILL_SECONDS}`,
    ...(probe.hasAudio ? ['-af', 'ebur128=peak=true:framelog=verbose'] : []),
    '-f', 'null', '-']);

  const warnings: FilmWarning[] = [];
  const black: [number, number][] = [...report.matchAll(/black_start:\s*(-?[\d.]+)\s+black_end:\s*([\d.]+)/g)]
    .map(match => [Math.max(0, Number(match[1])), Number(match[2])]);
  for (const [from, to] of black) {
    if (from < 0.05) warnings.push({ kind: 'black-start', from: 0, to: round(to) });
    else if (to - from >= BLACK_SECONDS) warnings.push({ kind: 'black', from: round(from), to: round(to) });
  }

  const ends = [...report.matchAll(/freeze_end: ([\d.]+)/g)].map(match => Number(match[1]));
  for (const [index, match] of [...report.matchAll(/freeze_start: (-?[\d.]+)/g)].entries()) {
    const from = Math.max(0, Number(match[1]));
    // A still stretch that lasts to the end of the film has no end line.
    const to = Math.min(ends[index] ?? duration, duration - ENDING_SECONDS);
    const isBlack = black.some(([start, end]) => start <= from + 0.1 && end >= to - 0.1);
    if (to - from >= STILL_SECONDS && !isBlack) warnings.push({ kind: 'still', from: round(from), to: round(to) });
  }

  const summary = report.slice(report.lastIndexOf('Integrated loudness:'));
  const measured = (pattern: RegExp) => {
    const value = Number(pattern.exec(summary)?.[1]);
    return Number.isFinite(value) ? value : undefined;
  };
  const loudness = probe.hasAudio ? measured(/I:\s+(-?[\d.]+) LUFS/) : undefined;
  const peak = probe.hasAudio ? measured(/Peak:\s+(-?[\d.]+) dBFS/) : undefined;
  // ebur128 reports silence as -70 LUFS.
  const silent = loudness === undefined || loudness <= -70;
  if (silent) warnings.push({ kind: 'no-sound' });
  else if (loudness < QUIETEST_LUFS) warnings.push({ kind: 'quiet', value: loudness });
  else if (loudness > LOUDEST_LUFS) warnings.push({ kind: 'loud', value: loudness });
  if (!silent && peak !== undefined && peak > PEAK_DB) warnings.push({ kind: 'peak', value: peak });

  return {
    durationSec: round(duration),
    sheetPath,
    ...(silent ? {} : { loudnessLufs: loudness, ...(peak === undefined ? {} : { truePeakDb: peak }) }),
    warnings,
  };
}

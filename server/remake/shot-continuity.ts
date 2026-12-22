import { z } from 'zod';
import type { AdaptedShotSpec } from '../../shared/remake-types.ts';

const cue = z.string().trim().min(1).max(320);
export const cutToNextSchema = z.object({
  kind: z.enum(['action', 'reaction']),
  leadOut: cue,
  nextFrame: cue,
  match: cue,
});

export const continuityDirection = [
  'For two consecutive shots of one scene, fill cutToNext on the earlier one. action means the same person continues the action; reaction means another person reacts to the previous shot. Omit it for scene changes, time jumps, separate montage and the last shot.',
  'Write the three cutToNext descriptions in English, at most 24 words each. leadOut is the visible cue and closing action before the cut, nextFrame is the pose and framing actually visible at the start of the next shot, and match covers only visible details shared at the cut. No dialogue.',
  'The system appends leadOut to the earlier shot\'s motion instruction, nextFrame to the next shot\'s first frame and motion instruction, and match to both. Check they agree with both shots\' visualPrompt and motionPrompt first.',
].join('\n');

export function canConnectShots(
  shot: AdaptedShotSpec,
  next: AdaptedShotSpec | undefined,
  cut: NonNullable<AdaptedShotSpec['cutToNext']>,
): boolean {
  return Boolean(next && shot.sceneId && shot.sceneId === next.sceneId &&
    (cut.kind === 'reaction' || shot.characterIds.some(id => next.characterIds.includes(id))));
}

// A cut belongs to a pair, not to either shot in isolation. Keep the draft
// editable and compile it only when building the workflow.
export function directShots(draft: AdaptedShotSpec[]): AdaptedShotSpec[] {
  const shots = draft.map((shot, i) => ({ ...shot, index: i + 1 }));
  for (const [i, shot] of shots.entries()) {
    const cut = shot.cutToNext;
    const next = shots[i + 1];
    if (!cut) continue;
    if (!canConnectShots(shot, next, cut)) {
      delete shot.cutToNext;
      continue;
    }
    const opening = 'Opening composition: ' + cut.nextFrame + '\nAt the opening only, where visible: ' + cut.match;
    const resume = cut.kind === 'action'
      ? 'Continue the movement from this pose without restarting it.'
      : 'Show the visible response from this viewpoint.';
    // The end pose may not exist yet at the start (e.g. a prop changing hands).
    shot.motionPrompt += '\nBefore the cut: ' + cut.leadOut + '\nEnd pose, where visible: ' + cut.match;
    next.visualPrompt += '\n' + opening;
    next.motionPrompt = [opening, resume, next.motionPrompt].join('\n');
  }
  return shots;
}

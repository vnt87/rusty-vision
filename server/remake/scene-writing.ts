import { MAX_EPISODE_SEC } from '../../shared/adapt-timing.ts';

// A generation segment may contain several camera setups and speaking turns.
export function sceneWritingDirection(maxSeconds: number): string {
  const limit = Number.isFinite(maxSeconds) && maxSeconds > 0
    ? 'each segment at most ' + Math.min(maxSeconds, MAX_EPISODE_SEC) + ' seconds'
    : 'segment lengths follow what the current model can film';
  return [
    `Live action, whole-scene filming. First play out a complete scene, then decide from the performance how many segments to generate and how long each is: ${limit}, the whole film at most ${MAX_EPISODE_SEC} seconds, ending once the story is told. Scene changes need a motive.`,
    'Following the user\'s direction, find the conflict most worth performing and the change the audience should feel at the end. Start from what the character is doing and use resistance to force a choice. Make clear what triggers action, who saw or heard what and how they respond, and finally show the consequence of the decision on screen. Cut subplots that change nothing.',
    'Walk it through once as the characters, then once from the camera\'s view. Check what each person knows, where props go and what actions cause; the audience must see or hear key changes. Across segments of a scene keep faces, clothing, voices and spatial direction. With several people, state who speaks to whom and who hands what to whom, and keep it consistent across cuts. When a key number or text drives causality, convey it through natural reaction or dialogue rather than tiny prop text. Tracking, focus changes and camera switches must keep up with the performance.',
    'Compare filming together with filming apart. Film interdependent actions, handovers and dialogue reactions continuously where possible. If occlusion would lose key information, staging is hard or a separate rhythm is needed, split within the scene. Cuts pick up the speed, eyelines and held objects of the previous action without replaying it.',
    'A segment may hold several lines and several speakers. Give each line its start and end within the segment, its speaker and the simultaneous action, express intent in spoken language and leave pauses and reactions. Sound may lead or use inner monologue; separate on-screen from off-screen, and only the person speaking face to face moves their lips.',
    'Check the whole segment against real speaking pace and action time, overlapping speech and action. If time is tight, trim branches and shorten lines while keeping the key choice and resolution. An audience that never saw the source must still understand the change.',
  ].join('\n');
}

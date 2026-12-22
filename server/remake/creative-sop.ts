import { BRAND } from '../../shared/brand.ts';
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { skillResourcesRoot } from '../paths.ts';
import { MAX_EPISODE_SEC } from '../../shared/adapt-timing.ts';
import { ADAPT_BEAT_STAGES } from '../../shared/remake-types.ts';
import type { AdaptAnalysis, AdaptSuggestion } from '../../shared/remake-types.ts';
import { continuityDirection } from './shot-continuity.ts';

const DEFAULT_SKILL_DIR = path.join(skillResourcesRoot(), 'skills', 'opentv-drama-adaptation');
const stages = ADAPT_BEAT_STAGES.join('|');

export interface CreativeSopBundle {
  skillDir: string;
  skillMarkdown: string;
  breakdownSop: string;
  screenwritingSop: string;
  directorSop: string;
}

function stripFrontmatter(markdown: string): string {
  return markdown.replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n*/, '').trim();
}

function readOptionalText(filePath: string): string {
  if (!existsSync(filePath)) return '';
  return stripFrontmatter(readFileSync(filePath, 'utf8'));
}

export function resolveCreativeSopDir(overrideDir?: string): string {
  return overrideDir ? path.resolve(overrideDir) : DEFAULT_SKILL_DIR;
}

/**
 * Loads the shared OpenTV short-drama adaptation SOP from
 * `skills/opentv-drama-adaptation/` so both MCP/canvas Agents and the
 * one-click adaptation backend read the exact same creative instructions.
 */
export function loadCreativeSopBundle(overrideDir?: string): CreativeSopBundle {
  const skillDir = resolveCreativeSopDir(overrideDir);
  const refsDir = path.join(skillDir, 'references');
  return {
    skillDir,
    skillMarkdown: readOptionalText(path.join(skillDir, 'SKILL.md')),
    breakdownSop: readOptionalText(path.join(refsDir, 'breakdown-sop.md')),
    screenwritingSop: readOptionalText(path.join(refsDir, 'screenwriting-sop.md')),
    directorSop: readOptionalText(path.join(refsDir, 'director-sop.md')),
  };
}

export function buildBreakdownSystemPrompt(opts?: { skillDir?: string }): string {
  const sop = loadCreativeSopBundle(opts?.skillDir);
  const sopBody = sop.breakdownSop || sop.skillMarkdown;

  return [
    'You are a senior breakdown director and adaptation planner for hit short dramas and motion comics.',
    `You share the following breakdown SOP with the ${BRAND.displayName} canvas agent. Follow it strictly:`,
    sopBody,
    '',
    'Your task: turn the reference short (time-ordered frames, any subtitles and audio-visual notes) or short story into a clear chain of character motives and dramatic cause and effect, character relationships, a conflict skeleton and a hit pacing pattern, then give 3 distinct, shootable adaptation suggestions (do not copy the story; keep its core dramatic structure and reskin or upgrade it).',
    'Output only valid JSON, with no explanation or markdown. Write every text value in the language of the source material; if unclear, use Vietnamese.',
    'Only for video breakdowns, use portraitFrameIndex for the beat number (from 1) where a person is clearly visible; use null if unsure. Use resolution for a complete ending and cliffhanger only when suspense remains.',
    'The JSON must strictly contain:',
    '{',
    '  "sourceTitle": "short title of the work",',
    '  "logline": "one-sentence plot summary (at most 30 words: who did what and what changed)",',
    '  "viralFormula": {',
    '    "openingHook": "how the opening grabs the audience through situation or character",',
    '    "coreConflict": "what the characters want and what drives the story",',
    '    "turningPoint": "the choice, action or information that changes things; leave empty if none",',
    '    "pacingNote": "summary of shot sizes, action and reaction, and information release rhythm"',
    '  },',
    '  "characters": [',
    '    { "id": "char_1", "name": "name in the source or a recognisable description", "archetype": "role type", "appearance": "key looks and clothing", "motivation": "core desire or goal", "arc": "how they change within the clip", "portraitFrameIndex": 1 }',
    '  ],',
    '  "relationships": [',
    '    { "from": "char_1", "to": "char_2", "label": "evidenced relationship", "tension": "the relationship and how it changes" }',
    '  ],',
    '  "beats": [',
    `    { "index": 1, "startSec": 0, "endSec": 4, "previewSec": 2, "timeRange": "00:00–00:04", "durationSec": 4, "stage": "${stages}", "summary": "concrete actions and reactions observed in the frames or text", "camera": "shot size and camera movement", "emotion": "emotional tension", "keyLine": "recognisable spoken line or subtitle, empty if none" }`,
    '  ],',
    '  "suggestions": [',
    '    {',
    '      "id": "sug_1",',
    '      "title": "catchy title of the adapted drama or direction",',
    '      "genreTag": "genre tag",',
    '      "hookPitch": "one-sentence selling point and opening hook",',
    '      "characterShifts": ["original character A → new setup", "original character B → new setup"],',
    '      "keptStructure": "which cause and effect, rhythm or emotional change is borrowed",',
    '      "visualStyle": "recommended visual style and palette",',
    '      "recommendedKind": "short-drama or comic-drama"',
    '    }',
    '  ]',
    '}',
    'Requirements: characters lists only evidenced core characters, at most 5, no extras. relationships connects only existing characters and is empty without evidence. suggestions must contain 3 clearly different directions. Never invent unrelated stock props or abrupt twists absent from the source.',
  ].join('\n');
}

export function buildSuggestionsSystemPrompt(opts?: { skillDir?: string }): string {
  const sop = loadCreativeSopBundle(opts?.skillDir);
  const sopExcerpt = [sop.breakdownSop, sop.screenwritingSop].filter(Boolean).join('\n\n') || sop.skillMarkdown;

  return [
    'You are a senior adaptation planning director for hit short dramas and motion comics.',
    `You share the following breakdown and screenwriting SOP with the ${BRAND.displayName} canvas agent. Follow it strictly:`,
    sopExcerpt,
    '',
    'The user was not satisfied with the previous suggestions. From the same source breakdown and core causal chain, devise 3 completely different, fresher adaptation directions.',
    'Choose which plot relationships and forms of expression to keep according to the user\'s preference. Events may be rewritten, but consequences must be set up.',
    'Output only valid JSON, with no markdown code block or explanation. Write text values in the language of the source material:',
    '{',
    '  "suggestions": [',
    '    {',
    '      "id": "sug_new_1",',
    '      "title": "a catchy new drama title",',
    '      "genreTag": "new genre tag (never repeat an earlier one)",',
    '      "hookPitch": "opening image hook and core contrast",',
    '      "characterShifts": ["original character A → new setup", "original character B → new setup"],',
    '      "keptStructure": "the technique borrowed and its job in the new story",',
    '      "visualStyle": "visual style, palette and lens texture",',
    '      "recommendedKind": "short-drama or comic-drama"',
    '    }',
    '  ]',
    '}',
    'Requirements: output 3 directions with clearly different genres, avoiding every genre and title already given.',
  ].join('\n');
}

export interface BuildScreenwritingPromptOptions {
  liveAction: boolean;
  aspectRatio: string;
  targetCharCount: number;
  shotCount: number | 'auto';
  useCustomOnly?: boolean;
  durationGuidance?: string;
  skillDir?: string;
}

export function buildScreenwritingSystemPrompt(opts: BuildScreenwritingPromptOptions): string {
  const sop = loadCreativeSopBundle(opts.skillDir);
  const sharedSop = [sop.screenwritingSop, sop.directorSop].filter(Boolean).join('\n\n') || sop.skillMarkdown;
  const durationRule =
    opts.durationGuidance?.trim() ||
    'Set each shot\'s durationSec to whole seconds that fit its action, pauses and reactions (no fixed length; the system adapts to the model limit)';

  return [
    `You are the ${BRAND.displayName} chief AI short drama director and adaptation screenwriter.`,
    `You share the following screenwriting and directing SOP with the ${BRAND.displayName} canvas agent. Carry it out strictly:`,
    sharedSop,
    '',
    ...(opts.liveAction
      ? [
          'Live-action requirement: film with real actors and real sets, keeping the story and period. Write the English descriptions of characters, scenes and first frames as live-action photography, keeping real skin texture, materials and ambient light, and excluding illustration, comic, animation and game rendering.',
        ]
      : []),
    opts.useCustomOnly
      ? 'The user set their own direction; ignore unselected suggestions. If only the style or genre changes, keep the source\'s key causality; if plot or ending changes are requested, rewrite per customDirection.'
      : 'Start from the chosen adaptation and adjust by customDirection. Keep the plot links compatible with the new direction and set up the changed parts as the user asks.',
    continuityDirection,
    'The current storyboard format has one speakerName per shot. dialogue holds only that character\'s spoken words, without names or stage directions. For turns in speech, cut to the next shot or bridge with action. Leave both fields empty when there is no dialogue.',
    'Output only valid JSON, with no markdown code block or explanation. Unless told otherwise, write titles, descriptions and dialogue in the language of the source material, or Vietnamese if unclear.',
    'JSON structure:',
    '{',
    '  "adaptedTitle": "new short drama title (2-8 words, catchy)",',
    '  "logline": "one sentence on what changes for the lead",',
    '  "characters": [',
    '    { "id": "c1", "name": "character name", "role": "function in the story", "sourceCharacterName": "matching source character (or \\"new\\")", "description": "persona, personality, goal and core conflict", "visualPrompt": "Detailed English character studio portrait prompt for consistent reference sheet (age, face, hairstyle, outfit, lighting, clean background, no text)", "voiceStyle": "voice description" }',
    '  ],',
    '  "scenes": [',
    '    { "id": "s1", "name": "scene name", "description": "scene description", "visualPrompt": "Detailed English empty environment establishing prompt (architecture, lighting, atmosphere, color palette, no people, no text)" }',
    '  ],',
    '  "shots": [',
    `    { "index": 1, "title": "shot title", "sceneId": "s1", "characterIds": ["c1"], "durationSec": 5, "stage": "${stages}", "tensionScore": 78, "camera": "slow close-up push / over-shoulder medium", "visualPrompt": "Detailed English keyframe image prompt freezing the opening instant right before the action, combining exact characters and scene, matching aspect ratio ${opts.aspectRatio}, cinematic composition, no subtitles or watermarks", "motionPrompt": "One continuous take in English: physical action in progress, timing, camera response, visible consequence and end state", "cutToNext": { "kind": "action", "leadOut": "Visible cue and action leading into the cut", "nextFrame": "Opening pose of the next shot", "match": "Shared physical details only" }, "dialogue": "concise spoken line leaving room for performance and reaction, empty string if none", "speakerName": "speaking character name" }`,
    '  ]',
    '}',
    `The source has about ${opts.targetCharCount} core characters. Use 1-5 characters as the new story needs; a solo piece is fine and background extras belong in scenes. Use 1-3 scenes, a single one is fine. tensionScore is an integer from 25 to 98. Use resolution for a complete ending and cliffhanger only when suspense remains.`,
    opts.shotCount === 'auto'
      ? 'Decide the number of shots from plot, dialogue, reactions and duration steps. The source length only describes the material; time the film by the chosen main line and real steps.'
      : `shots must contain exactly ${opts.shotCount} shots.`,
    'The durationSec of all shots totals at most ' + MAX_EPISODE_SEC + ' seconds. Prefer finishing one scene with cause and reaction. Before output, recheck against the model\'s available steps; if too long, restructure and keep the ending.',
    durationRule,
  ].join('\n');
}

export interface BuildDraftUserPayloadInput {
  analysis: AdaptAnalysis;
  selectedSuggestion?: AdaptSuggestion;
  customDirection: string;
  useCustomOnly: boolean;
  targetStyle: string;
  shotCount: number | 'auto';
  aspectRatio: string;
}

/**
 * Builds the structured user payload for `draftScript`, preserving every
 * causality clue from the reference breakdown (including `timeRange` and
 * `keyLine` which carry key contrast dialogue and suspicion hooks).
 */
export function buildDraftUserPayload(input: BuildDraftUserPayloadInput): Record<string, unknown> {
  const { analysis } = input;
  return {
    referenceAnalysis: {
      title: analysis.sourceTitle,
      durationSec: analysis.durationSec,
      selectedRanges: analysis.evidence?.ranges,
      selectionReason: analysis.evidence?.selectionReason,
      adaptationFocus: analysis.evidence?.adaptationFocus,
      logline: analysis.logline,
      viralFormula: analysis.viralFormula,
      characters: analysis.characters,
      relationships: analysis.relationships,
      beats: analysis.beats.map(({ index, timeRange, durationSec, stage, summary, camera, emotion, keyLine }) => ({
        index, durationSec,
        ...(timeRange ? { timeRange } : {}),
        stage,
        summary,
        camera,
        emotion,
        ...(keyLine ? { keyLine } : {}),
      })),
    },
    adaptationIntent: {
      mode: input.useCustomOnly
        ? 'user_custom_redirect'
        : input.customDirection
          ? 'keep_core_causality_with_user_tweaks'
          : 'keep_core_causality_in_new_world',
      causalityRule: input.useCustomOnly
        ? 'Follow the user\'s customDirection, separating style changes from plot rewrites. New plot must be self-consistent.'
        : 'Keep the plot links the chosen direction needs. Check that odd or triggering actions are motivated and results follow from what came before. Where customDirection asks for a change, follow the user first.',
    },
    selectedSuggestion: input.selectedSuggestion,
    customDirection: input.customDirection,
    targetStyle: input.targetStyle,
    shotCount: input.shotCount,
    aspectRatio: input.aspectRatio,
  };
}

import type { AspectRatio, NodeType } from '../shared/types.ts';

export interface OptimizePromptInput {
  prompt: string;
  nodeType: NodeType;
  mode?: string;
  aspectRatio?: AspectRatio;
  locale?: string;
  styleHints?: string[];
}

export interface OptimizePromptResult {
  optimizedPrompt: string;
  source: 'llm' | 'local';
  model?: string;
}

export interface TextGeneratorLike {
  generateText(input: {
    model?: string;
    providerId?: string;
    prompt: string;
    systemPrompt?: string;
    temperature?: number;
    maxTokens?: number;
    signal?: AbortSignal;
  }): Promise<{
    text: string;
    model: string;
    providerId?: string;
  }>;
}

const MENTION_PATTERN = /@\[[^\]\r\n]+\]|@[^\s@.!?,;:()\[\]]+/g;
const VIETNAMESE_LETTER = /[ăđơưạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ]/i;

function extractMentions(text: string): string[] {
  const matches = text.match(MENTION_PATTERN) ?? [];
  return Array.from(new Set(matches));
}

function preserveMentions(original: string, optimized: string): string {
  const originalMentions = extractMentions(original);
  if (originalMentions.length === 0) return optimized;
  const missing = originalMentions.filter((m) => !optimized.includes(m));
  if (missing.length === 0) return optimized;
  return `${missing.join(' ')} ${optimized}`.trim();
}

function stripWrappingQuotes(text: string): string {
  let out = text.trim();
  // Remove markdown code fences if the model wrapped its output
  out = out.replace(/^```(?:text|markdown|prompt)?\s*/i, '').replace(/\s*```$/i, '').trim();
  if (
    (out.startsWith('"') && out.endsWith('"')) ||
    (out.startsWith('“') && out.endsWith('”'))
  ) {
    out = out.slice(1, -1).trim();
  }
  return out;
}

function detectVi(prompt: string, locale?: string): boolean {
  if (VIETNAMESE_LETTER.test(prompt)) return true;
  if (locale) return locale.toLowerCase().startsWith('vi');
  return false;
}

export function buildOptimizeSystemPrompt(input: OptimizePromptInput): string {
  const isVi = detectVi(input.prompt, input.locale);
  const langRule = isVi ? 'Output must be vivid, concise Vietnamese.' : 'Output must be vivid, concise English.';
  const mentionRule = 'Preserve any @mention tokens (e.g. @Image1, @ActorA) verbatim without renaming or removing them.';
  const formatRule = 'Return ONLY the refined prompt text as a single clean paragraph with no title, quotes, markdown, or preamble.';

  const mode = (input.mode ?? '').toLowerCase();

  let scenarioGuidance = '';
  switch (input.nodeType) {
    case 'image':
      if (mode === 'image-to-image') {
        scenarioGuidance = 'Scenario: Image-to-image editing. Clarify what subject identity and composition to preserve, and specify lighting, texture, palette, and atmospheric refinements.';
      } else if (mode === 'upscale') {
        scenarioGuidance = 'Scenario: High-res image upscale & enhancement. Emphasize crisp micro-textures, clean edges, natural lighting fidelity, and zero artifacts.';
      } else {
        scenarioGuidance = 'Scenario: Cinematic text-to-image. Enrich subject details, framing & lens composition, cinematic lighting (key/rim/ambient), color mood, depth of field, and filmic texture.';
      }
      break;

    case 'video':
      if (mode === 'first-last-frame') {
        scenarioGuidance = 'Scenario: First-to-last frame video transition. Focus on smooth motion progression between start and end frames, camera trajectory (dolly/pan/orbit), natural subject continuity, and lighting evolution.';
      } else if (mode === 'reference-to-video') {
        scenarioGuidance = 'Scenario: Reference-to-video. Maintain reference subject consistency while detailing character performance, camera movement, environmental motion, and cinematic pacing.';
      } else {
        scenarioGuidance = 'Scenario: Cinematic video generation. Emphasize clear physical motion, explicit camera movement (slow dolly-in, tracking, handheld, crane), temporal progression, ambient dynamics, and filmic realism.';
      }
      break;

    case 'audio':
      if (mode === 'text-to-music') {
        scenarioGuidance = 'Scenario: Background music generation. Specify genre, instrumentation, emotional arc, tempo/rhythm feel, and studio mix atmosphere.';
      } else if (mode === 'text-to-sfx' || mode === 'text-to-sound-effects') {
        scenarioGuidance = 'Scenario: Sound effects generation. Detail acoustic source material, impact/action texture, spatial reverb, layered ambient cues, and clean attack/decay envelope.';
      } else {
        scenarioGuidance = 'Scenario: Voiceover / dialogue script refinement. Preserve the core meaning while improving natural spoken rhythm, emotional subtext, and pacing for voice delivery. Avoid stage-direction brackets.';
      }
      break;

    case 'script':
      scenarioGuidance = 'Scenario: Script & shotlist prompt. Clarify scene setting, visual action beats, dramatic pacing, and crisp dialogue so it breaks down cleanly into storyboard shots.';
      break;

    case 'director':
      scenarioGuidance = 'Scenario: AI Director story brief. Expand the core dramatic hook, visual world-building, character traits, tonal atmosphere, and beat progression for multi-shot workflow breakdown.';
      break;

    case 'stage3d':
      scenarioGuidance = 'Scenario: 3D virtual stage blocking. Specify spatial layout, foreground/midground/background props, actor blocking, lighting setup, and camera vantage points.';
      break;

    case 'text':
    default:
      scenarioGuidance = 'Scenario: Creative brief & prompt text. Clarify core imagery, sensory details, emotional tone, and narrative specificity while staying concise.';
      break;
  }

  const extraContext: string[] = [];
  if (input.aspectRatio && (input.nodeType === 'image' || input.nodeType === 'video')) {
    extraContext.push(`Aspect ratio: ${input.aspectRatio}`);
  }
  if (input.styleHints && input.styleHints.length > 0) {
    extraContext.push(
      `Selected style hints: ${input.styleHints.join(', ')}`,
    );
  }

  return [
    'You are an expert film & AIGC prompt director who refines rough drafts into precise, high-craft production prompts.',
    scenarioGuidance,
    extraContext.length > 0 ? extraContext.join(' | ') : '',
    mentionRule,
    langRule,
    formatRule,
  ]
    .filter(Boolean)
    .join('\n');
}

export function buildFallbackOptimizedPrompt(input: OptimizePromptInput): string {
  const raw = input.prompt.trim();
  const isVi = detectVi(raw, input.locale);
  const mode = (input.mode ?? '').toLowerCase();
  const styleSuffix =
    input.styleHints && input.styleHints.length > 0
      ? isVi
        ? `, theo phong cách hình ảnh ${input.styleHints.join(', ')}`
        : `, styled with ${input.styleHints.join(', ')}`
      : '';

  if (input.nodeType === 'image') {
    if (mode === 'upscale') {
      return isVi
        ? `${raw}, nâng cấp chi tiết siêu phân giải, vân chất liệu sắc nét chân thực, chuyển sáng tối tự nhiên, sạch không lỗi${styleSuffix}`
        : `${raw}, ultra-high-resolution detail enhancement, crisp micro-textures, natural tonal transitions, clean artifact-free finish${styleSuffix}`;
    }
    return isVi
      ? `${raw}, bố cục điện ảnh nhiều lớp chiều sâu, ánh sáng chính tự nhiên và viền sáng mềm, màu sắc tinh tế, chất liệu chân thực${styleSuffix}`
      : `${raw}, cinematic framing and layered depth of field, sculpted key light with subtle rim lighting, refined color grading and rich material textures${styleSuffix}`;
  }

  if (input.nodeType === 'video') {
    if (mode === 'first-last-frame') {
      return isVi
        ? `${raw}, máy quay đẩy trượt liền mạch, chủ thể chuyển động tự nhiên, ánh sáng thay đổi êm, giữ tính liên tục điện ảnh${styleSuffix}`
        : `${raw}, smooth continuous camera dolly transition, fluid natural subject motion, seamless lighting continuity, cinematic pacing${styleSuffix}`;
    }
    return isVi
      ? `${raw}, máy quay bám theo chậm kiểu điện ảnh, chuyển động cơ thể và môi trường tự nhiên, ánh sáng khối nhiều lớp, nhịp chuyển động ổn định${styleSuffix}`
      : `${raw}, cinematic slow tracking camera movement, lifelike subject and environmental dynamics, atmospheric volumetric lighting, smooth fluid motion${styleSuffix}`;
  }

  if (input.nodeType === 'audio') {
    if (mode === 'text-to-music') {
      return isVi
        ? `${raw}, phối khí nhạc phim nhiều lớp, cảm xúc dâng dần, âm sắc nhạc cụ ấm và rõ, không gian hòa âm rộng`
        : `${raw}, layered cinematic score arrangement, expressive dynamic build, warm detailed instrumentation, spacious studio mix`;
    }
    if (mode === 'text-to-sfx' || mode === 'text-to-sound-effects') {
      return isVi
        ? `${raw}, hiệu ứng âm thanh nổi độ trung thực cao, nguồn âm rõ thật, vang không gian tự nhiên, mở và tắt âm gọn`
        : `${raw}, high-fidelity stereo sound effect, crisp realistic acoustic texture, natural spatial reverb, clean attack and decay`;
    }
    return raw;
  }

  if (input.nodeType === 'stage3d') {
    return isVi
      ? `${raw}, phân rõ tiền cảnh, trung cảnh, hậu cảnh và vị trí nhân vật, ánh sáng chính và viền điện ảnh, chừa chỗ cho góc máy toàn và cận`
      : `${raw}, clear foreground-midground-background spatial staging, intentional actor blocking, cinematic key and rim lighting, ready for wide and close-up camera coverage`;
  }

  if (input.nodeType === 'script' || input.nodeType === 'director') {
    return isVi
      ? `${raw}. Không khí hình ảnh đậm và giàu kịch tính, bối cảnh rõ ràng, hành động nhân vật cụ thể, nhịp cảm xúc dồn dần, dễ chia thành nhiều cảnh quay.`
      : `${raw}. Strong visual atmosphere and dramatic tension with clear setting establishment, expressive character action beats, and rhythmic pacing ready for multi-shot breakdown.`;
  }

  return isVi
    ? `${raw}, hình ảnh và cảm xúc cụ thể rõ ràng, giàu chất điện ảnh và chi tiết kể chuyện`
    : `${raw}, vivid and specific visual imagery with cinematic mood and clear narrative detail`;
}

export async function optimizeNodePrompt(
  providers: TextGeneratorLike | null | undefined,
  input: OptimizePromptInput,
  signal?: AbortSignal,
): Promise<OptimizePromptResult> {
  const raw = input.prompt.trim();
  if (!raw) {
    return { optimizedPrompt: '', source: 'local' };
  }

  const systemPrompt = buildOptimizeSystemPrompt(input);
  const userPrompt = detectVi(raw, input.locale)
    ? `Optimize the following prompt and answer in Vietnamese:\n${raw}`
    : `Optimize the following prompt:\n${raw}`;

  if (providers) {
    try {
      const res = await providers.generateText({
        prompt: userPrompt,
        systemPrompt,
        temperature: 0.7,
        maxTokens: 600,
        signal,
      });
      const cleaned = stripWrappingQuotes(res.text || '');
      if (cleaned.length > 0) {
        return {
          optimizedPrompt: preserveMentions(raw, cleaned),
          source: 'llm',
          model: res.model,
        };
      }
    } catch {
      // Fall back gracefully when no text model/provider is configured or reachable.
    }
  }

  return {
    optimizedPrompt: preserveMentions(raw, buildFallbackOptimizedPrompt(input)),
    source: 'local',
  };
}

export interface TranslatePromptInput {
  prompt: string;
  nodeType?: NodeType;
  targetLang?: 'vi' | 'en';
}

export interface TranslatePromptResult {
  translatedPrompt: string;
  source: 'llm' | 'unavailable';
  targetLang: 'vi' | 'en';
  model?: string;
}

export function resolveTranslateTargetLang(prompt: string, explicit?: 'vi' | 'en'): 'vi' | 'en' {
  if (explicit === 'vi' || explicit === 'en') return explicit;
  return VIETNAMESE_LETTER.test(prompt) ? 'en' : 'vi';
}

export function buildTranslateSystemPrompt(input: TranslatePromptInput): string {
  const target = resolveTranslateTargetLang(input.prompt, input.targetLang);
  const direction =
    target === 'en'
      ? 'Translate the prompt into natural, cinematic production English.'
      : 'Translate the prompt into natural, cinematic production Vietnamese.';
  const mentionRule = 'Preserve every @mention token (such as @[Image 1] or @Hero) verbatim without translating, renaming, or removing it.';
  const formatRule = 'Return ONLY the translated prompt text with no quotes, markdown, or explanation.';

  return [direction, mentionRule, formatRule].join('\n');
}

export async function translateNodePrompt(
  providers: TextGeneratorLike | null | undefined,
  input: TranslatePromptInput,
  signal?: AbortSignal,
): Promise<TranslatePromptResult> {
  const raw = input.prompt.trim();
  const targetLang = resolveTranslateTargetLang(raw, input.targetLang);
  if (!raw) {
    return { translatedPrompt: '', source: 'unavailable', targetLang };
  }

  if (providers) {
    try {
      const res = await providers.generateText({
        prompt:
          targetLang === 'en'
            ? `Translate to English:\n${raw}`
            : `Translate to Vietnamese:\n${raw}`,
        systemPrompt: buildTranslateSystemPrompt(input),
        temperature: 0.3,
        maxTokens: 600,
        signal,
      });
      const cleaned = stripWrappingQuotes(res.text || '');
      if (cleaned.length > 0) {
        return {
          translatedPrompt: preserveMentions(raw, cleaned),
          source: 'llm',
          targetLang,
          model: res.model,
        };
      }
    } catch {
      // Surface unavailable gracefully so the UI does not overwrite the user's draft with an identical string.
    }
  }

  return {
    translatedPrompt: raw,
    source: 'unavailable',
    targetLang,
  };
}

import h3Copy from './local-h3-copy.json' with { type: 'json' };
import { standardGptImage } from './image-ratios.ts';
import type { ModelDescriptor, VideoAudioCapability } from './types.ts';
import { isLocalCodingAgentModel } from './local-agent-models.ts';

export type ModelTagTone = 'new' | 'hot' | 'value' | 'fast' | 'audio' | 'alpha';

export interface ModelTagBadge {
  id: string;
  labelVi: string;
  labelEn: string;
  tone: ModelTagTone;
}

export type { VideoAudioCapability } from './types.ts';

export interface ModelPresentationMeta {
  tags: ModelTagBadge[];
  estimatedSeconds: number;
  etaLabel: string;
  summaryVi: string;
  summaryEn: string;
  supportsTransparentBg: boolean;
  audioCapability: VideoAudioCapability;
  powerCredits?: number;
}

const ALWAYS_ON_AUDIO_SLUGS = new Set(['magi-2', 'wan-2.7']);
const NATIVE_AUDIO_SLUGS = new Set([
  'doubao-seedance-2-5-260628',
  'doubao-seedance-2-5-flash-261115',
  'doubao-seedance-2-0',
  'seedance-2.5',
  'seedance-2.5-flash',
  'seedance-2.0',
  'magi-2',
  'wan-2.7',
  'happywan',
]);

function normalizeToken(model: Pick<ModelDescriptor, 'id' | 'name' | 'displayName'>): string {
  return `${model.id} ${model.name} ${model.displayName}`.toLowerCase();
}

function bareSlug(modelId: string): string {
  return modelId.trim().replace(/^(opendesign|fal|wavespeed):/i, '').toLowerCase();
}

export function supportsModelTransparentBackground(model?: Pick<ModelDescriptor, 'id' | 'name' | 'displayName' | 'modality'> & Partial<Pick<ModelDescriptor, 'providerKind' | 'compatible'>> | null): boolean {
  if (!model || model.modality !== 'image') return false;
  if (model.providerKind === 'openai-compatible') {
    return model.compatible?.protocol !== 'ark-images' && standardGptImage(model.id);
  }
  const token = normalizeToken(model);
  return (
    /seedream[- ]5[.-]5/.test(token) ||
    /gpt[- ]image[- ]2/.test(token) ||
    /nano[- ]banana[- ]3/.test(token)
  );
}

export function getVideoAudioCapability(model?: Pick<ModelDescriptor, 'id' | 'name' | 'displayName' | 'modality' | 'supportsAudioOutput' | 'providerKind' | 'compatible' | 'available'> | null): VideoAudioCapability {
  if (!model || model.modality !== 'video') return 'unsupported';
  if (model.providerKind === 'openai-compatible') {
    return model.available === false ? 'unknown' : model.compatible?.audioControl ?? 'unknown';
  }
  const slug = bareSlug(model.id);
  const token = normalizeToken(model);
  if (ALWAYS_ON_AUDIO_SLUGS.has(slug) || /\bmagi-2\b|\bwan[- ]2\.7\b/.test(token)) {
    return 'always-on';
  }
  if (
    model.supportsAudioOutput ||
    NATIVE_AUDIO_SLUGS.has(slug) ||
    /seedance[- ]2|happywan|veo[- ]3|kling[- ]3|kling[- ]4|h3|hailuo/.test(token)
  ) {
    return 'toggle';
  }
  return 'unsupported';
}

export function estimateModelSeconds(model: Pick<ModelDescriptor, 'id' | 'name' | 'displayName' | 'modality' | 'estimatedSeconds' | 'categories'>): number {
  if (typeof model.estimatedSeconds === 'number' && Number.isFinite(model.estimatedSeconds) && model.estimatedSeconds > 0) {
    return Math.round(model.estimatedSeconds);
  }
  const token = normalizeToken(model);
  const isFast = /\b(flash|fast|highspeed|lite|mini|turbo|lightning)\b/.test(token) ||
    model.categories.some((c) => /fast/i.test(c));

  switch (model.modality) {
    case 'image':
      if (/upscal/.test(token)) return 15;
      if (isFast) return 10;
      return 20;
    case 'video':
      if (/upscal/.test(token)) return 30;
      if (/lipsync/.test(token)) return 40;
      if (isFast || /happywan/.test(token)) return 45;
      if (/seedance[- ]2\.5|magi[- ]2|kling[- ]4|pro|ultra|max/.test(token)) return 75;
      return 60;
    case 'audio':
      if (/music|bgm/.test(token)) return 25;
      return 8;
    case 'text':
    default:
      return 5;
  }
}

export function estimateRunPowerCredits(costUsd?: number, explicitPower?: number): number | undefined {
  if (typeof explicitPower === 'number' && Number.isFinite(explicitPower) && explicitPower > 0) {
    return Math.max(1, Math.round(explicitPower));
  }
  if (typeof costUsd !== 'number' || !Number.isFinite(costUsd) || costUsd <= 0) {
    return undefined;
  }
  return Math.max(1, Math.round(costUsd * 250));
}

function resolveModelSummaries(model: ModelDescriptor): { vi: string; en: string } {
  if (model.providerKind === 'local-agent' || isLocalCodingAgentModel(model.id, model.providerId)) {
    const customDesc = model.description?.trim();
    return {
      vi: customDesc || `Tách kịch bản và tạo văn bản bằng ${model.displayName} đã cài trên máy`,
      en: customDesc || `Run script breakdown & text generation via local ${model.displayName}`,
    };
  }
  const token = normalizeToken(model);
  if (/seedream[- ]5[.-]5/.test(token)) {
    return {
      vi: 'Ảnh chân thực, chỉnh sửa ổn định, hỗ trợ nền trong suốt',
      en: 'Photoreal generation with stable editing & native transparent background',
    };
  }
  if (/seedream[- ]5/.test(token)) {
    return {
      vi: 'Tiết kiệm, hiểu lời nhắc tốt và giữ nhân vật nhất quán',
      en: 'High-value character-consistent image generation',
    };
  }
  if (/nano[- ]banana[- ]3/.test(token)) {
    return {
      vi: 'Hiểu hình và chữ chính xác cao, ảnh ba góc nhân vật và chỉnh sửa nhất quán',
      en: 'Crisp character turnarounds, multi-angle shots & consistent edits',
    };
  }
  if (/nano[- ]banana/.test(token)) {
    return {
      vi: 'Phác phân cảnh nhanh và ảnh phong cách truyện tranh, anime',
      en: 'Fast storyboard keyframes & stylized illustration',
    };
  }
  if (/gpt[- ]image[- ]2\.6.*sunburst/.test(token)) {
    return {
      vi: 'Bìa minh họa giàu chi tiết, ánh sáng chất liệu và tách nền trong suốt',
      en: 'High-detail cover art, dramatic lighting & transparent backgrounds',
    };
  }
  if (/gpt[- ]image[- ]2\.6.*flare/.test(token)) {
    return {
      vi: 'Dàn chữ chính xác, áp phích và nền trong suốt',
      en: 'Accurate typography, poster craft & transparent backgrounds',
    };
  }
  if (/gpt[- ]image[- ]2\.5/.test(token)) {
    return {
      vi: 'Phác thảo cực nhanh giá rẻ để thử nhiều ý tưởng',
      en: 'Ultra-budget rapid storyboard prototyping',
    };
  }
  if (/kling[- ]image/.test(token)) {
    return {
      vi: 'Ánh sáng chân dung tả thực và trộn nhiều ảnh tham chiếu',
      en: 'Cinematic photoreal portraits & multi-reference fusion',
    };
  }
  if (/h3[- ]image.*highspeed/.test(token)) {
    return {
      vi: 'Chế độ cực nhanh để lọc phân cảnh và thiết kế nhân vật',
      en: 'High-speed generation for rapid storyboard iteration',
    };
  }
  if (/h3[- ]image/.test(token)) {
    return {
      vi: 'Chân dung tả thực cân bằng, chất ảnh phim ngắn',
      en: 'Balanced photoreal stills for short-drama scenes',
    };
  }
  if (/upscal/.test(token)) {
    return {
      vi: 'Phóng to và tinh chỉnh, giữ chi tiết chất liệu và đường nét',
      en: 'High-definition upscaling preserving crisp micro-textures',
    };
  }
  if (/seedance[- ]2\.5.*flash/.test(token)) {
    return {
      vi: 'Video điện ảnh 480P/720P tốc độ cao, đồng bộ tiếng và hình',
      en: 'Fast 480P/720P video generation with native synchronized audio',
    };
  }
  if (/seedance[- ]2\.5/.test(token)) {
    return {
      vi: 'Video 1080P đầu bảng, chuyển máy điện ảnh và âm thanh đồng bộ',
      en: 'Flagship 1080P cinematic video with native audio',
    };
  }
  if (/magi[- ]2/.test(token)) {
    return {
      vi: 'Video 1080P tham chiếu đa năng kèm âm thanh gốc',
      en: '1080P omni-reference cinematic video with built-in audio',
    };
  }
  if (/wan[- ]2\.7/.test(token)) {
    return {
      vi: 'Video 720P/1080P chuyển máy mượt, tiếng hình ổn định',
      en: 'Smooth 720P/1080P motion with synchronized audio',
    };
  }
  if (/wan[- ]2\.5.*extend/.test(token)) {
    return {
      vi: 'Kéo dài cảnh quay tự nhiên, giữ liền mạch hình và động tác',
      en: 'Seamless clip extension with consistent motion',
    };
  }
  if (/gemini[- ]omni.*extend/.test(token)) {
    return {
      vi: 'Viết tiếp video đa phương thức kèm âm thanh gốc',
      en: 'Multimodal clip extension with native audio',
    };
  }
  if (/gemini[- ]omni/.test(token)) {
    return {
      vi: 'Tạo video đa phương thức đồng bộ tiếng hình, lặp nhanh',
      en: 'Native multimodal video with synchronized audio',
    };
  }
  if (/happywan.*extend/.test(token)) {
    return {
      vi: 'Viết tiếp video với 1/10 chi phí, có âm thanh gốc',
      en: '1/10-cost seamless video extension with native audio',
    };
  }
  if (/happywan/.test(token)) {
    return {
      vi: 'Chuyển động vật lý chất điện ảnh, nhiều chế độ, 1/10 chi phí',
      en: '1/10-cost cinematic video with fluid physical motion',
    };
  }
  if (/kling[- ]4|kling[- ]3/.test(token)) {
    return {
      vi: 'Hành động mạnh, điều khiển khung đầu và cuối ổn định',
      en: 'High-dynamic action & steady first/last-frame camera control',
    };
  }
  if (/h3/.test(token)) {
    if (model.providerKind === 'local-video' && model.modality === 'video') {
      return {
        ...h3Copy.video,
      };
    }
    return {
      vi: 'Mô hình video chủ lực cho phim ngắn, 1/10 chi phí, ra phim nhanh',
      en: '1/10-cost workhorse video model for rapid short-drama cuts',
    };
  }
  const fallback = model.description?.trim() ?? '';
  return {
    vi: fallback || `Mô hình tạo ${model.displayName}`,
    en: fallback || `${model.displayName} generation model`,
  };
}

export function getModelPresentation(model: ModelDescriptor): ModelPresentationMeta {
  const token = normalizeToken(model);
  const tags: ModelTagBadge[] = [];

  const pushTag = (tag: ModelTagBadge) => {
    if (tags.length < 2 && !tags.some((t) => t.id === tag.id)) {
      tags.push(tag);
    }
  };

  if (model.providerKind === 'local-agent' || isLocalCodingAgentModel(model.id, model.providerId)) {
    pushTag({ id: 'local-agent', labelVi: 'Agent trên máy', labelEn: 'Local Agent', tone: 'hot' });
  }

  if (
    /seedream[- ]5[.-]5|gpt[- ]image[- ]2\.6|kling[- ]image[- ]4|kling[- ]4|magi[- ]2|seedance[- ]2\.5|happywan/.test(token) ||
    model.featured
  ) {
    if (/seedream[- ]5[.-]5|gpt[- ]image[- ]2\.6|kling[- ]image[- ]4|kling[- ]4|magi[- ]2|seedance[- ]2\.5-flash/.test(token)) {
      pushTag({ id: 'new', labelVi: 'Mới', labelEn: 'New', tone: 'new' });
    } else if (/seedance[- ]2\.5|wan[- ]2\.7|nano[- ]banana[- ]3|happywan/.test(token)) {
      pushTag({ id: 'hot', labelVi: 'Phổ biến', labelEn: 'Popular', tone: 'hot' });
    }
  }

  if (model.providerKind !== 'local-video' && model.costTier === 'budget-10x') {
    pushTag({ id: 'value', labelVi: '1/10 giá', labelEn: '1/10 Cost', tone: 'value' });
  }

  if (/\b(flash|fast|highspeed|lite|mini|turbo)\b/.test(token) || model.categories.some((c) => /fast/i.test(c))) {
    pushTag({ id: 'fast', labelVi: 'Nhanh', labelEn: 'Fast', tone: 'fast' });
  }

  const audioCapability = getVideoAudioCapability(model);
  if (audioCapability === 'toggle' || audioCapability === 'always-on') {
    pushTag({ id: 'audio', labelVi: 'Âm thanh gốc', labelEn: 'Audio', tone: 'audio' });
  }

  const supportsTransparentBg = supportsModelTransparentBackground(model);
  if (supportsTransparentBg) {
    pushTag({ id: 'alpha', labelVi: 'Nền trong suốt', labelEn: 'Alpha', tone: 'alpha' });
  }

  const estimatedSeconds = estimateModelSeconds(model);
  const summaries = resolveModelSummaries(model);
  const powerCredits = estimateRunPowerCredits(model.priceUsd, model.powerCost);

  return {
    tags,
    estimatedSeconds,
    etaLabel: `${estimatedSeconds}s`,
    summaryVi: summaries.vi,
    summaryEn: summaries.en,
    supportsTransparentBg,
    audioCapability,
    powerCredits,
  };
}

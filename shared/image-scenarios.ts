import type { AspectRatio } from './types.ts';

export type ImageScenarioCategory = 'storyboard' | 'lighting' | 'space' | 'sheet';

export type ImageScenarioIconKey =
  | 'storyboard-blocking'
  | 'storyboard'
  | 'grid-25'
  | 'grid-4'
  | 'clock-3'
  | 'clock-5'
  | 'portrait-texture'
  | 'cinema-lighting'
  | 'panorama-720'
  | 'grid-9'
  | 'char-3view'
  | 'face-3view'
  | 'char-sheet'
  | 'scene-sheet'
  | 'product-sheet';

export interface ImageScenarioPreset {
  id: string;
  category: ImageScenarioCategory;
  icon: ImageScenarioIconKey;
  labelVi: string;
  labelEn: string;
  descriptionVi: string;
  descriptionEn: string;
  promptDirective: string;
  recommendedMode: 'text-to-image' | 'image-to-image';
  recommendedAspectRatio?: AspectRatio;
  isNew?: boolean;
}

export const IMAGE_SCENARIO_SECTIONS: ReadonlyArray<{
  category: ImageScenarioCategory;
  column: 1 | 2;
  labelVi: string;
  labelEn: string;
}> = [
  { category: 'storyboard', column: 1, labelVi: 'Phân cảnh và kể chuyện', labelEn: 'Storyboard & Narrative' },
  { category: 'lighting', column: 1, labelVi: 'Chất liệu và ánh sáng', labelEn: 'Texture & Lighting' },
  { category: 'space', column: 2, labelVi: 'Không gian và góc máy', labelEn: 'Space & Camera Angles' },
  { category: 'sheet', column: 2, labelVi: 'Bảng thiết kế', labelEn: 'Design Sheets' },
];

export const IMAGE_SCENARIO_PRESETS: ReadonlyArray<ImageScenarioPreset> = [
  {
    id: 'storyboard-blocking',
    category: 'storyboard',
    icon: 'storyboard-blocking',
    labelVi: 'Bảng phân cảnh điều phối',
    labelEn: 'Blocking Storyboard',
    descriptionVi: 'Bảng phân cảnh có mũi tên di chuyển máy và vị trí đứng của nhân vật',
    descriptionEn: 'Storyboard frames showing actor blocking and camera movement cues',
    promptDirective:
      'multi-panel cinematic blocking storyboard sheet with clear camera movement and actor staging continuity across frames, unified character appearance and lighting',
    recommendedMode: 'image-to-image',
    recommendedAspectRatio: '16:9',
    isNew: true,
  },
  {
    id: 'storyboard-sequence',
    category: 'storyboard',
    icon: 'storyboard',
    labelVi: 'Bảng phân cảnh',
    labelEn: 'Storyboard',
    descriptionVi: 'Phân cảnh nhiều ô tiêu chuẩn, làm rõ sự thay đổi cỡ cảnh',
    descriptionEn: 'Clean multi-panel narrative storyboard with progressive shot framing',
    promptDirective:
      'clean multi-panel film storyboard grid depicting consecutive narrative beats from wide establishing shot to medium action and expressive close-up',
    recommendedMode: 'text-to-image',
    recommendedAspectRatio: '16:9',
  },
  {
    id: 'storyboard-25-grid',
    category: 'storyboard',
    icon: 'grid-25',
    labelVi: 'Phân cảnh liền mạch 25 ô',
    labelEn: '25-Grid Sequential Shots',
    descriptionVi: 'Lưới 5×5 chuỗi hành động liên tục, giữ nhân vật và bối cảnh nhất quán',
    descriptionEn: '5x5 high-density continuous shot sequence preserving identity & setting',
    promptDirective:
      '5x5 grid of 25 sequential cinematic film frames showing continuous step-by-step action progression, strict character and environment consistency across every cell',
    recommendedMode: 'image-to-image',
    recommendedAspectRatio: '1:1',
  },
  {
    id: 'storyboard-4-grid',
    category: 'storyboard',
    icon: 'grid-4',
    labelVi: 'Diễn biến bốn ô',
    labelEn: '4-Panel Plot Progression',
    descriptionVi: 'Bốn ô 2×2 diễn biến mở, phát triển, chuyển, kết',
    descriptionEn: '2x2 four-beat narrative progression storyboard',
    promptDirective:
      '2x2 four-panel sequential cinematic storyboard illustrating clear dramatic setup, escalation, turning point, and reaction with consistent character and lighting',
    recommendedMode: 'image-to-image',
    recommendedAspectRatio: '16:9',
  },
  {
    id: 'time-plus-3s',
    category: 'storyboard',
    icon: 'clock-3',
    labelVi: 'Suy diễn: 3 giây sau',
    labelEn: 'Scene Progression +3s',
    descriptionVi: 'Dựa trên hình hiện tại, suy diễn hành động và ánh sáng 3 giây sau',
    descriptionEn: 'Predict the natural action and framing 3 seconds after the reference',
    promptDirective:
      'direct temporal continuation 3 seconds later from the reference frame, maintaining exact subject identity, wardrobe, environment, and lighting while advancing the physical action',
    recommendedMode: 'image-to-image',
  },
  {
    id: 'time-plus-5s',
    category: 'storyboard',
    icon: 'clock-5',
    labelVi: 'Suy diễn: 5 giây sau',
    labelEn: 'Scene Progression +5s',
    descriptionVi: 'Suy diễn diễn biến và thay đổi cỡ cảnh 5 giây sau',
    descriptionEn: 'Predict the dramatic progression and camera shift 5 seconds later',
    promptDirective:
      'cinematic continuation 5 seconds after the reference frame, preserving exact character, outfit, and scene consistency with evolved action, expression, and camera angle',
    recommendedMode: 'image-to-image',
  },
  {
    id: 'portrait-texture',
    category: 'lighting',
    icon: 'portrait-texture',
    labelVi: 'Chỉnh chất chân dung',
    labelEn: 'Portrait Skin & Texture',
    descriptionVi: 'Giữ đặc điểm nhân vật, tăng kết cấu da và chất chụp studio điện ảnh',
    descriptionEn: 'Refine natural skin pores, micro-textures, and filmic portrait depth',
    promptDirective:
      'editorial cinematic portrait refinement, natural authentic skin micro-texture, subtle specular highlights, fine hair detail, soft directional key light, filmic depth',
    recommendedMode: 'image-to-image',
  },
  {
    id: 'cinema-lighting',
    category: 'lighting',
    icon: 'cinema-lighting',
    labelVi: 'Chỉnh ánh sáng điện ảnh',
    labelEn: 'Cinematic Lighting Grade',
    descriptionVi: 'Tái tạo ánh sáng khối, ven sau và tương phản sáng tối kịch tính',
    descriptionEn: 'Re-sculpt volumetric lighting, rim separation, and cinematic contrast',
    promptDirective:
      'cinematic lighting relight, sculpted key and rim light separation, atmospheric volumetric light shafts, balanced shadow roll-off, rich film color grading',
    recommendedMode: 'image-to-image',
  },
  {
    id: 'panorama-720',
    category: 'space',
    icon: 'panorama-720',
    labelVi: 'Toàn cảnh 720',
    labelEn: '720° Panorama',
    descriptionVi: 'Tạo ảnh toàn cảnh rộng của không gian, tiện đặt nhiều góc máy',
    descriptionEn: 'Seamless equirectangular / ultra-wide 720° panoramic environment',
    promptDirective:
      'seamless 360-degree equirectangular panoramic environment view, continuous spatial architecture, consistent horizon and ambient lighting across the full panorama',
    recommendedMode: 'text-to-image',
    recommendedAspectRatio: '21:9',
  },
  {
    id: 'multicam-9-grid',
    category: 'space',
    icon: 'grid-9',
    labelVi: 'Chín góc máy',
    labelEn: '9-Angle Multi-Cam Grid',
    descriptionVi: 'Lưới 3×3 cùng một cảnh hoặc chủ thể từ nhiều góc máy',
    descriptionEn: '3x3 multi-camera coverage grid from wide to close-up angles',
    promptDirective:
      '3x3 nine-panel multi-camera coverage sheet of the exact same subject and scene from 9 distinct angles (wide, low angle, high angle, over-the-shoulder, side profile, close-up), strict consistency',
    recommendedMode: 'image-to-image',
    recommendedAspectRatio: '1:1',
  },
  {
    id: 'character-3-view',
    category: 'sheet',
    icon: 'char-3view',
    labelVi: 'Nhân vật ba góc nhìn',
    labelEn: 'Character 3-View Turnaround',
    descriptionVi: 'Toàn thân chuẩn tỷ lệ: chính diện, cạnh, sau lưng',
    descriptionEn: 'Front, side profile, and back full-body turnaround sheet',
    promptDirective:
      'clean character turnaround reference sheet showing full-body front view, side profile view, and back view side-by-side on a neutral studio background, identical proportions and outfit details',
    recommendedMode: 'text-to-image',
    recommendedAspectRatio: '16:9',
  },
  {
    id: 'face-3-view',
    category: 'sheet',
    icon: 'face-3view',
    labelVi: 'Khuôn mặt ba góc nhìn',
    labelEn: 'Face 3-View Sheet',
    descriptionVi: 'Đặc tả khuôn mặt: chính diện, ba phần tư, nghiêng',
    descriptionEn: 'Front, 3/4, and side profile close-up facial reference sheet',
    promptDirective:
      'character facial expression and head turnaround sheet showing close-up front view, 3/4 angle, and side profile on a clean neutral backdrop, consistent facial structure and hair',
    recommendedMode: 'image-to-image',
    recommendedAspectRatio: '16:9',
  },
  {
    id: 'character-concept-sheet',
    category: 'sheet',
    icon: 'char-sheet',
    labelVi: 'Bảng thiết kế nhân vật',
    labelEn: 'Character Concept Sheet',
    descriptionVi: 'Hình chính, chi tiết trang phục, biểu cảm và phụ kiện',
    descriptionEn: 'Hero pose plus outfit, accessories, and expression callouts',
    promptDirective:
      'production character design concept sheet featuring main standing pose, costume material callouts, close-up expression variants, and signature props on a clean neutral layout',
    recommendedMode: 'text-to-image',
    recommendedAspectRatio: '16:9',
  },
  {
    id: 'scene-concept-sheet',
    category: 'sheet',
    icon: 'scene-sheet',
    labelVi: 'Bảng thiết kế bối cảnh',
    labelEn: 'Environment Concept Sheet',
    descriptionVi: 'Cấu trúc kiến trúc, ảnh không khí chính và vật liệu khu vực quan trọng',
    descriptionEn: 'Establishing environment art with architectural & mood details',
    promptDirective:
      'cinematic environment production design sheet with wide establishing composition, architectural material details, lighting mood key, and spatial depth',
    recommendedMode: 'text-to-image',
    recommendedAspectRatio: '16:9',
  },
  {
    id: 'product-concept-sheet',
    category: 'sheet',
    icon: 'product-sheet',
    labelVi: 'Bảng thiết kế sản phẩm',
    labelEn: 'Prop / Product Sheet',
    descriptionVi: 'Cấu trúc và chất liệu đạo cụ hoặc sản phẩm từ nhiều góc',
    descriptionEn: 'Multi-angle prop & product design breakdown sheet',
    promptDirective:
      'studio product and prop concept design sheet showing hero three-quarter render, orthographic front/side views, and crisp material/surface details on neutral backdrop',
    recommendedMode: 'text-to-image',
    recommendedAspectRatio: '16:9',
  },
];

export function findImageScenario(id?: string): ImageScenarioPreset | undefined {
  if (!id) return undefined;
  return IMAGE_SCENARIO_PRESETS.find((item) => item.id === id);
}

export function applyImageScenarioToPrompt(
  prompt: string,
  scenarioId?: string,
  background?: 'auto' | 'opaque' | 'transparent',
): string {
  const parts: string[] = [];
  const trimmed = prompt.trim();
  const scenario = findImageScenario(scenarioId);

  if (scenario) {
    parts.push(scenario.promptDirective);
  }
  if (trimmed) {
    parts.push(trimmed);
  }
  if (background === 'transparent') {
    const bgNote = 'isolated main subject cleanly on a pure transparent background, no backdrop shadow';
    if (!trimmed.toLowerCase().includes('transparent background')) {
      parts.push(bgNote);
    }
  } else if (background === 'opaque') {
    const bgNote = 'complete cohesive scene background, no transparent cutout';
    if (!trimmed.toLowerCase().includes('cohesive scene background')) {
      parts.push(bgNote);
    }
  }
  return parts.join(', ').trim();
}

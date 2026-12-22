import type { MaterialCategory, MaterialPreset } from './types.ts';

export const MATERIAL_CATEGORY_TABS: Array<{
  id: MaterialCategory;
  label: string;
  labelEn: string;
}> = [
  { id: 'character', label: 'Nhân vật', labelEn: 'Characters' },
  { id: 'style', label: 'Phong cách', labelEn: 'Styles' },
  { id: 'palette', label: 'Phối màu', labelEn: 'Palettes' },
  { id: 'composition', label: 'Bố cục', labelEn: 'Composition' },
  { id: 'rhythm', label: 'Nhịp dựng', labelEn: 'Rhythm' },
  { id: 'camera', label: 'Máy quay', labelEn: 'Camera' },
];

export const OFFICIAL_MATERIAL_PRESETS: MaterialPreset[] = [
  // ======================== Characters ========================
  {
    id: 'char-linye-detective',
    category: 'character',
    name: 'Lâm Dạ · Thám tử đêm mưa cyber',
    nameEn: 'Lin Ye · Neon Detective',
    description: 'Áo khoác đen, tóc ướt, ánh mắt lạnh, sẹo nhỏ ở chân mày phải; hợp nam chính phim ngắn trinh thám đô thị, cyber.',
    promptSnippet:
      'Chinese young man in his late 20s, sharp jawline, subtle scar above right eyebrow, damp black hair, dark tailored trench coat with glowing cyan collar trim, brooding expression',
    tags: ['Nam chính phim ngắn', 'Cyber', 'Trinh thám'],
    source: 'official',
    aspectHint: '9:16',
    characterSheet: {
      appearance: '27-year-old East Asian man, sharp features, wet black hair, thin scar on the right brow',
      wardrobe: 'long black trench coat, charcoal high-neck knit, cold blue light strip at the collar',
      voiceStyle: 'low, restrained male voice, slow and magnetic',
    },
  },
  {
    id: 'char-suwan-hacker',
    category: 'character',
    name: 'Tô Vãn · Cô gái hacker neon',
    nameEn: 'Su Wan · Neon Hacker',
    description: 'Tóc bạc ngắn, áo mưa trong suốt kiểu công nghệ, điềm tĩnh và sắc sảo; hợp nữ chính đô thị hoặc khoa học viễn tưởng.',
    promptSnippet:
      'East Asian young woman, sleek silver-ash bob hair, translucent techwear rain jacket over black crop top, luminous holographic visor glasses, calm determined gaze',
    tags: ['Nữ chính truyện tranh', 'Công nghệ', 'Viễn tưởng'],
    source: 'official',
    aspectHint: '9:16',
    characterSheet: {
      appearance: '22-year-old East Asian woman, silver ear-length hair, sharp cool gaze',
      wardrobe: 'translucent technical rain jacket, black tactical base layer, holographic visor',
      voiceStyle: 'clear, intelligent female voice with a crisp rhythm',
    },
  },
  {
    id: 'char-shenqing-sword',
    category: 'character',
    name: 'Thẩm Thanh · Kiếm khách Trường An cyber',
    nameEn: 'Shen Qing · Cyber ChangAn Swordsman',
    description: 'Trang phục Đường thêu đen huyền, tay giả cơ khí, kiếm vân đồng; nhân vật chính của truyện cổ trang cyber.',
    promptSnippet:
      'Chinese martial hero in dark ink embroidered Tang-style robe with subtle gold circuit patterns, sleek obsidian cybernetic left forearm, holding a bronze-glowing jian sword',
    tags: ['Cổ trang cyber', 'Truyện tranh', 'Võ hiệp'],
    source: 'official',
    aspectHint: '9:16',
    characterSheet: {
      appearance: 'young swordsman, high ponytail, bold handsome features',
      wardrobe: 'black and gold Tang-style martial robe, precise dark-gold mechanical left forearm',
      voiceStyle: 'steady, chivalrous young male voice',
    },
  },
  {
    id: 'char-ceo-ceo',
    category: 'character',
    name: 'Cố Trầm · Tổng tài lạnh lùng',
    nameEn: 'Gu Chen · Urban Drama Lead',
    description: 'Vest xám đậm may đo, kính gọng vàng, khí thế áp đảo; hợp phim ngắn tình cảm đô thị có lật kèo.',
    promptSnippet:
      'Handsome East Asian man in early 30s, tailored charcoal three-piece suit, thin gold-rimmed glasses, sleek swept-back dark hair, composed commanding aura',
    tags: ['Tình cảm đô thị', 'Phim lật kèo', 'Hiện đại'],
    source: 'official',
    aspectHint: '9:16',
    characterSheet: {
      appearance: '30-year-old city man, slicked-back hair, thin gold-rimmed glasses',
      wardrobe: 'tailored charcoal suit, deep wine silk tie',
      voiceStyle: 'magnetic, steady bass voice',
    },
  },

  // ======================== Styles ========================
  {
    id: 'style-cinematic-neon',
    category: 'style',
    name: 'Điện ảnh neon kiểu Vương Gia Vệ',
    nameEn: 'Cinematic Neon Noir',
    description: 'Đường nhựa ướt phản chiếu, hạt phim 35mm, neon mờ ảo, cảm xúc dồn nén.',
    promptSnippet:
      'cinematic live-action film still, 35mm anamorphic lens, wet asphalt reflections, atmospheric rain mist, subtle film grain, dramatic chiaroscuro lighting',
    tags: ['Phim người thật', 'Điện ảnh', 'Cảnh đêm'],
    source: 'official',
  },
  {
    id: 'style-guofeng-cyber-comic',
    category: 'style',
    name: 'Truyện tranh cổ trang cyber',
    nameEn: 'Cyber Guofeng Motion Comic',
    description: 'Nét vẽ công bút sắc, đèn lồng neon trên kiến trúc huyền ảo, ánh sáng cyber đắp dày, phong cách dễ nhận diện.',
    promptSnippet:
      'high-detail Chinese donghua / motion comic illustration, crisp ink linework, Tang dynasty architecture fused with glowing holographic lanterns, dramatic rim light, ultra detailed',
    tags: ['Truyện tranh', 'Cổ trang', 'Cyber'],
    source: 'official',
  },
  {
    id: 'style-urban-glossy',
    category: 'style',
    name: 'Chất phim đô thị cao cấp',
    nameEn: 'Glossy Urban Drama',
    description: 'Da trong trẻo, đường chân trời qua cửa kính lớn, ánh sáng mềm sang trọng; hợp phim ngắn dọc ăn khách.',
    promptSnippet:
      'high-end modern urban TV drama photography, clean studio softbox key light, luxury penthouse glass backdrop, crisp focus, natural skin texture',
    tags: ['Phim đô thị', 'Tả thực', 'Khung dọc'],
    source: 'official',
  },
  {
    id: 'style-korean-webtoon',
    category: 'style',
    name: 'Truyện tranh cuộn đắp màu tinh xảo',
    nameEn: 'Premium Webtoon Paint',
    description: 'Kết hợp cel-shading và đắp dày, mắt và tóc bắt sáng mạnh; hợp truyện tình cảm, kỳ ảo.',
    promptSnippet:
      'premium Korean/Chinese webtoon key art, luminous cel-shaded painterly finish, expressive eyes, flowing hair strands, dramatic bloom highlights',
    tags: ['Truyện tranh', 'Anime', 'Duy mỹ'],
    source: 'official',
  },

  // ======================== Palettes ========================
  {
    id: 'palette-teal-amber',
    category: 'palette',
    name: 'Tương phản neon lam cam',
    nameEn: 'Teal & Amber Neon',
    description: 'Nền đêm mưa xanh lạnh điểm neon cam hổ phách, kịch tính mạnh.',
    promptSnippet:
      'color palette of deep midnight teal, electric cyan, and warm amber-orange neon accents, high cinematic contrast',
    tags: ['Nóng lạnh', 'Trinh thám', 'Cyber'],
    source: 'official',
    swatchColors: ['#0b1d26', '#16c2d5', '#ff8c38', '#ffd29d'],
  },
  {
    id: 'palette-ink-crimson-gold',
    category: 'palette',
    name: 'Đen huyền và vàng đỏ',
    nameEn: 'Obsidian Crimson & Gold',
    description: 'Nền đen huyền với đỏ chu sa và hoa văn vàng; lựa chọn hàng đầu cho sử thi cổ trang.',
    promptSnippet:
      'color palette of obsidian ink black, vermilion crimson, and burnished antique gold highlights, rich ceremonial atmosphere',
    tags: ['Cổ trang', 'Truyện tranh', 'Sử thi'],
    source: 'official',
    swatchColors: ['#111015', '#b8292f', '#e0a94f', '#f4dec2'],
  },
  {
    id: 'palette-champagne-slate',
    category: 'palette',
    name: 'Xám lạnh champagne sang trọng',
    nameEn: 'Champagne & Slate',
    description: 'Xám trung tính ít bão hòa và điểm sáng vàng champagne; hợp phim thương trường và tình cảm.',
    promptSnippet:
      'sophisticated muted slate gray and warm champagne gold color grading, clean editorial look',
    tags: ['Đô thị', 'Sang trọng', 'Tả thực'],
    source: 'official',
    swatchColors: ['#1e2229', '#4a5260', '#c7b299', '#f2e8dc'],
  },
  {
    id: 'palette-violet-magenta',
    category: 'palette',
    name: 'Đêm tím điện quang',
    nameEn: 'Electric Violet Dusk',
    description: 'Neon tím đậm và hồng cánh sen tạo không khí bí ẩn mộng ảo hoặc lãng mạn tận thế.',
    promptSnippet:
      'vivid deep violet, ultraviolet mist, and magenta neon edge lighting, dreamy nocturnal palette',
    tags: ['Cảnh đêm', 'Kỳ ảo', 'Neon'],
    source: 'official',
    swatchColors: ['#160f29', '#5a2ca0', '#e040fb', '#98e2ff'],
  },

  // ======================== Composition ========================
  {
    id: 'comp-vertical-rule-thirds',
    category: 'composition',
    name: 'Bố cục một phần ba khung dọc 9:16',
    nameEn: '9:16 Vertical Rule of Thirds',
    description: 'Nhân vật ở một phần ba phía trên, chừa vùng an toàn cho phụ đề; bố cục vàng của phim ngắn.',
    promptSnippet:
      'vertical 9:16 framing, subject positioned in upper-third rule-of-thirds intersection, clean headroom, lower quarter uncluttered for dialogue subtitles',
    tags: ['Phim dọc', 'Vùng phụ đề'],
    source: 'official',
    aspectHint: '9:16',
  },
  {
    id: 'comp-ots-confrontation',
    category: 'composition',
    name: 'Đối đầu qua vai',
    nameEn: 'Over-the-Shoulder Confrontation',
    description: 'Vai mờ ở tiền cảnh tạo áp lực đối thoại, tập trung vào biểu cảm nhỏ của đối phương.',
    promptSnippet:
      'over-the-shoulder two-shot composition, blurred foreground silhouette framing the speaker in sharp focus, intense dramatic tension',
    tags: ['Đối thoại', 'Xung đột', 'Lật kèo'],
    source: 'official',
  },
  {
    id: 'comp-dutch-suspense',
    category: 'composition',
    name: 'Góc nghiêng Hà Lan',
    nameEn: 'Dutch Angle Suspense',
    description: 'Đường chân trời nghiêng 12 độ tạo cảm giác nguy cơ, mất cân bằng và áp lực tâm lý.',
    promptSnippet:
      'subtle 12-degree Dutch tilt composition, diagonal leading lines, psychological tension and urgency',
    tags: ['Trinh thám', 'Cao trào', 'Nguy cơ'],
    source: 'official',
  },
  {
    id: 'comp-low-angle-hero',
    category: 'composition',
    name: 'Góc thấp ngước lên',
    nameEn: 'Low-Angle Heroic Frame',
    description: 'Ngước từ thấp làm nhân vật và công trình thêm bề thế; hợp cảnh phản đòn, thức tỉnh.',
    promptSnippet:
      'dramatic low-angle upward framing, towering architectural background converging overhead, heroic dominant presence',
    tags: ['Cảnh đinh', 'Khí thế', 'Hành động'],
    source: 'official',
  },

  // ======================== Rhythm ========================
  {
    id: 'rhythm-hook-3s',
    category: 'rhythm',
    name: 'Cắt nhanh 3 giây móc người xem',
    nameEn: '3s Viral Hook Pacing',
    description: 'Mở bằng động tác mạnh rồi đặc tả ánh mắt đứng hình, giữ chân trong 3 giây đầu.',
    promptSnippet:
      'snappy kinetic motion, sudden dramatic eye-contact pause at climax, high-retention 3-second short-drama hook pacing',
    tags: ['3 giây vàng', 'Mở đầu', 'Nhịp nhanh'],
    source: 'official',
  },
  {
    id: 'rhythm-slow-tension',
    category: 'rhythm',
    name: 'Quay chậm đẩy cảm xúc',
    nameEn: 'Slow-Motion Emotional Beat',
    description: 'Mưa, tóc, tà áo chuyển động chậm cùng độc thoại nội tâm hoặc ánh mắt hé lộ.',
    promptSnippet:
      'graceful slow-motion movement, drifting rain droplets and subtle fabric motion, lingering emotional suspense',
    tags: ['Cảm xúc', 'Độc thoại', 'Quay chậm'],
    source: 'official',
  },
  {
    id: 'rhythm-action-impact',
    category: 'rhythm',
    name: 'Nhịp đòn đánh dứt khoát',
    nameEn: 'Action Impact Beat',
    description: 'Lấy đà rồi bùng nổ; hợp cảnh võ hiệp, giao đấu và rượt đuổi.',
    promptSnippet:
      'explosive kinetic burst with crisp motion blur, sharp anticipation pose followed by decisive strike',
    tags: ['Hành động', 'Giao đấu', 'Bùng nổ'],
    source: 'official',
  },

  // ======================== Camera ========================
  {
    id: 'cam-dolly-in-closeup',
    category: 'camera',
    name: 'Đẩy máy đặc tả (Dolly In)',
    nameEn: 'Slow Dolly-In Close-up',
    description: 'Đẩy chậm và vững đến cận mắt nhân vật, phóng đại biểu cảm và chấn động tâm lý.',
    promptSnippet:
      'smooth slow dolly-in camera movement closing into an expressive medium close-up, shallow 85mm f/1.4 depth of field',
    tags: ['Đẩy máy', 'Vi biểu cảm', 'Đặc tả'],
    source: 'official',
  },
  {
    id: 'cam-orbit-hero',
    category: 'camera',
    name: 'Lia cung tròn (Orbit)',
    nameEn: 'Dramatic Orbit Arc',
    description: 'Xoay nửa vòng quanh nhân vật, hé lộ bối cảnh đổi thay và khoảnh khắc thức tỉnh.',
    promptSnippet:
      'cinematic 90-degree orbital camera arc around the subject, parallax background lights sweeping past',
    tags: ['Xoay vòng', 'Thức tỉnh', 'Cảnh đinh'],
    source: 'official',
  },
  {
    id: 'cam-handheld-chase',
    category: 'camera',
    name: 'Cầm tay bám theo',
    nameEn: 'Handheld Tracking Follow',
    description: 'Rung nhẹ theo nhịp thở khi bám nhân vật chạy hoặc lẻn đi, nhập vai rất mạnh.',
    promptSnippet:
      'immersive handheld tracking shot following closely behind/beside the character, dynamic 35mm wide-angle energy',
    tags: ['Bám theo', 'Rượt đuổi', 'Hiện trường'],
    source: 'official',
  },
  {
    id: 'cam-crane-reveal',
    category: 'camera',
    name: 'Nâng máy mở toàn cảnh (Crane Up)',
    nameEn: 'Crane Up Establishing Reveal',
    description: 'Từ chi tiết nâng lên để lộ toàn thành phố neon hay Trường An cyber.',
    promptSnippet:
      'sweeping crane-up camera reveal rising from street-level subject to panoramic glowing skyline',
    tags: ['Cảnh trống', 'Mở phim', 'Đại cảnh'],
    source: 'official',
  },
];

export const QUICK_PROMPT_TEMPLATES: Array<{
  id: string;
  label: string;
  modality: 'image' | 'video' | 'script' | 'audio';
  prompt: string;
}> = [
  {
    id: 'qp-short-drama-rain',
    label: 'Mở màn đối đầu đêm mưa neon',
    modality: 'image',
    prompt:
      'Rain-soaked neon street at night, a cold-eyed detective in a black trench coat stops under an umbrella and looks back, wet asphalt reflecting cyan and amber neon, 9:16 cinematic short-drama opening frame',
  },
  {
    id: 'qp-comic-changan',
    label: 'Kiếm khách trên mái Trường An cyber',
    modality: 'image',
    prompt:
      'Cyber Chang\'an at night, a grid of holographic lanterns flickering over the grand avenue, a swordsman in black Tang robes stands on the eaves, the dark-gold mechanical left arm glowing faint bronze, cyber historical motion-comic style',
  },
  {
    id: 'qp-i2v-dolly',
    label: 'Đẩy máy + mưa bay gió nhẹ',
    modality: 'video',
    prompt:
      'The camera pushes slowly toward the character\'s eyes, fine rain falls at a slant, coat hem and wet hair sway, neon reflections ripple in the water, the expression turns from wary to shocked',
  },
  {
    id: 'qp-tts-suspense',
    label: 'Lồng tiếng dẫn chuyện bí ẩn',
    modality: 'audio',
    prompt: '“Đêm mưa ba năm trước, thứ biến mất không phải một người, mà là cả một đoạn ký ức đã bị xóa.”',
  },
];

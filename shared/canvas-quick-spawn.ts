import referenceLabels from './reference-labels.json' with { type: 'json' };
import type { NodeType } from './types.ts';
import {
  NODE_CONNECTION_WHITELIST,
  getNodeInputPorts,
  getNodeOutputPorts,
  type PortChannel,
  type PortSpec,
} from './canvas-port-specs.ts';

export interface QuickSpawnOption {
  id: string;
  nodeType: NodeType;
  mode?: string;
  labelVi: string;
  labelEn: string;
  descVi: string;
  descEn: string;
  channel: PortChannel;
  targetHandle?: string;
  sourceHandle?: string;
}

export interface UniversalQuickSpawnItem extends QuickSpawnOption {
  disabled?: boolean;
  disabledReasonVi?: string;
  disabledReasonEn?: string;
  badge?: string;
}

function buildUpstreamOptionsForPort(port: PortSpec): QuickSpawnOption[] {
  const targetHandle = port.id;
  switch (port.channel) {
    case 'image': {
      const isFirst = port.id === 'first_frame';
      const isLast = port.id === 'last_frame';
      return [
        {
          id: `up-image-${targetHandle}`,
          nodeType: 'image',
          mode: 'text-to-image',
          labelVi: isFirst
            ? 'Văn bản thành ảnh (khung đầu)'
            : isLast
              ? 'Văn bản thành ảnh (khung cuối)'
              : 'Văn bản thành ảnh (ảnh tham chiếu)',
          labelEn: isFirst
            ? 'Generate First Frame'
            : isLast
              ? 'Generate Last Frame'
              : 'Generate Reference Image',
          descVi: isFirst
            ? 'Tạo hình khung đầu và nối vào cổng này'
            : isLast
              ? 'Tạo hình khung cuối và nối vào cổng này'
              : 'Tạo ảnh tham chiếu hoặc khung chính và nối vào cổng này',
          descEn: isFirst
            ? 'Generate a first-frame image for this port'
            : isLast
              ? 'Generate a last-frame image for this port'
              : 'Generate a reference or keyframe image',
          channel: 'image',
          sourceHandle: 'out_image',
          targetHandle,
        },
      ];
    }
    case 'text':
      return [
        {
          id: `up-text-${targetHandle}`,
          nodeType: 'text',
          labelVi: 'Câu lệnh văn bản',
          labelEn: 'Text Prompt',
          descVi: 'Viết hoặc trau chuốt mô tả hình ảnh và cốt truyện',
          descEn: 'Write or refine prompt text',
          channel: 'text',
          sourceHandle: 'out_text',
          targetHandle,
        },
        {
          id: `up-script-${targetHandle}`,
          nodeType: 'script',
          mode: 'chat',
          labelVi: 'Phân cảnh kịch bản',
          labelEn: 'Storyboard Script',
          descVi: 'Tách cảnh quay và lời thoại có cấu trúc',
          descEn: 'Break down structured shots and dialogue',
          channel: 'text',
          sourceHandle: 'out_text',
          targetHandle,
        },
        {
          id: `up-director-${targetHandle}`,
          nodeType: 'director',
          mode: 'director',
          labelVi: 'Đạo diễn AI',
          labelEn: 'AI Director',
          descVi: 'Tự lên phân cảnh từ ý tưởng và xuất chỉ dẫn',
          descEn: 'Plan storyboards and direct downstream nodes',
          channel: 'text',
          sourceHandle: 'out_text',
          targetHandle,
        },
      ];
    case 'video':
      return [
        {
          id: `up-video-${targetHandle}`,
          nodeType: 'video',
          mode: 'image-to-video',
          labelVi: 'Đoạn video',
          labelEn: 'Video Clip',
          descVi: 'Tạo đoạn video mới làm đầu vào',
          descEn: 'Generate a video clip as upstream input',
          channel: 'video',
          sourceHandle: 'out_video',
          targetHandle,
        },
        {
          id: `up-editor-${targetHandle}`,
          nodeType: 'editor',
          labelVi: 'Đoạn đã ghép',
          labelEn: 'Stitched Clip',
          descVi: 'Ghép nhiều tư liệu bằng trình dựng rồi đưa vào',
          descEn: 'Combine clips in an editor before feeding here',
          channel: 'video',
          sourceHandle: 'out_video',
          targetHandle,
        },
      ];
    case 'audio':
      return [
        {
          id: `up-audio-tts-${targetHandle}`,
          nodeType: 'audio',
          mode: 'text-to-speech',
          labelVi: 'Lồng tiếng (TTS)',
          labelEn: 'Voiceover (TTS)',
          descVi: 'Tạo lời thoại nhân vật hoặc lời dẫn',
          descEn: 'Synthesize speech or dialogue audio',
          channel: 'audio',
          sourceHandle: 'out_audio',
          targetHandle,
        },
        {
          id: `up-audio-bgm-${targetHandle}`,
          nodeType: 'audio',
          mode: 'text-to-music',
          labelVi: 'Nhạc nền (BGM)',
          labelEn: 'Background Music (BGM)',
          descVi: 'Tạo rãnh nhạc theo cảm xúc và không khí',
          descEn: 'Generate atmospheric background music',
          channel: 'audio',
          sourceHandle: 'out_audio',
          targetHandle,
        },
        {
          id: `up-audio-sfx-${targetHandle}`,
          nodeType: 'audio',
          mode: 'text-to-sfx',
          labelVi: 'Hiệu ứng (SFX)',
          labelEn: 'Sound Effects (SFX)',
          descVi: 'Tạo tiếng môi trường và tiếng động',
          descEn: 'Generate ambient or action sound effects',
          channel: 'audio',
          sourceHandle: 'out_audio',
          targetHandle,
        },
      ];
  }
}

export function getQuickSpawnOptions(
  anchorType: NodeType,
  direction: 'downstream' | 'upstream',
  handleId?: string | null,
  anchorMode?: string,
): QuickSpawnOption[] {
  if (direction === 'upstream') {
    const inputPorts = getNodeInputPorts(anchorType, anchorMode);
    const trimmed = handleId?.trim();

    if (trimmed && trimmed !== 'in') {
      const targetPort = inputPorts.find((p) => p.id === trimmed);
      if (targetPort) {
        return buildUpstreamOptionsForPort(targetPort);
      }
    }

    const seenChannels = new Set<PortChannel>();
    const options: QuickSpawnOption[] = [];
    for (const port of inputPorts) {
      if (seenChannels.has(port.channel)) continue;
      seenChannels.add(port.channel);
      options.push(...buildUpstreamOptionsForPort(port));
    }
    return options;
  }

  const outputPorts = getNodeOutputPorts(anchorType);
  const trimmedOut = handleId?.trim();
  const srcPort =
    !trimmedOut || trimmedOut === 'out'
      ? outputPorts[0]
      : outputPorts.find((p) => p.id === trimmedOut) ?? outputPorts[0];
  const sourceHandle = srcPort?.id ?? 'out_text';

  switch (anchorType) {
    case 'text':
    case 'script':
    case 'director': {
      const options: QuickSpawnOption[] = [
        {
          id: 'down-image-t2i',
          nodeType: 'image',
          mode: 'text-to-image',
          labelVi: 'Văn bản thành ảnh',
          labelEn: 'Text to Image',
          descVi: 'Tạo khung chính hoặc hình nhân vật từ câu lệnh',
          descEn: 'Generate keyframe or character still from prompt',
          channel: 'text',
          sourceHandle,
          targetHandle: 'prompt',
        },
        {
          id: 'down-video-t2v',
          nodeType: 'video',
          mode: 'text-to-video',
          labelVi: 'Văn bản thành video',
          labelEn: 'Text to Video',
          descVi: 'Tạo đoạn video trực tiếp từ câu lệnh',
          descEn: 'Generate video clip directly from prompt',
          channel: 'text',
          sourceHandle,
          targetHandle: 'prompt',
        },
        {
          id: 'down-script-chat',
          nodeType: 'script',
          mode: 'chat',
          labelVi: 'Phân cảnh kịch bản',
          labelEn: 'Storyboard Script',
          descVi: 'Viết rộng hoặc tách kịch bản nhiều cảnh quay',
          descEn: 'Expand or break down multi-shot script',
          channel: 'text',
          sourceHandle,
          targetHandle: 'prompt',
        },
      ];
      if (anchorType !== 'director') {
        options.push({
          id: 'down-director',
          nodeType: 'director',
          mode: 'director',
          labelVi: 'Đạo diễn AI',
          labelEn: 'AI Director',
          descVi: 'Tự lên phân cảnh và nối các bước sản xuất tiếp theo',
          descEn: 'Plan shots and auto-wire production pipeline',
          channel: 'text',
          sourceHandle,
          targetHandle: 'prompt',
        });
      }
      options.push(
        {
          id: 'down-audio-tts',
          nodeType: 'audio',
          mode: 'text-to-speech',
          labelVi: 'Lồng tiếng',
          labelEn: 'Voiceover TTS',
          descVi: 'Chuyển lời thoại thành rãnh giọng đọc',
          descEn: 'Synthesize script or dialogue into voiceover',
          channel: 'text',
          sourceHandle,
          targetHandle: 'prompt',
        },
        {
          id: 'down-text',
          nodeType: 'text',
          labelVi: 'Nút văn bản',
          labelEn: 'Text Node',
          descVi: 'Viết tiếp, trau chuốt hoặc tách câu lệnh từ nội dung đầu vào',
          descEn: 'Refine, expand, or rewrite prompt text',
          channel: 'text',
          sourceHandle,
          targetHandle: 'prompt',
        },
        {
          id: 'down-stage3d-brief',
          nodeType: 'stage3d',
          labelVi: 'Phim trường ảo 3D',
          labelEn: '3D Director Stage',
          descVi: 'Dựng mô hình 3D và bố cục máy quay theo chỉ dẫn',
          descEn: 'Build 3D set blocking & camera framing from brief',
          channel: 'text',
          sourceHandle,
          targetHandle: 'prompt',
        },
      );
      return options;
    }
    case 'image':
      return [
        {
          id: 'down-video-i2v',
          nodeType: 'video',
          mode: 'image-to-video',
          labelVi: 'Video từ khung đầu',
          labelEn: 'Image to Video',
          descVi: 'Dùng ảnh này làm khung đầu để tạo chuyển động',
          descEn: 'Animate this image as the first frame',
          channel: 'image',
          sourceHandle,
          targetHandle: 'first_frame',
        },
        {
          id: 'down-video-flf',
          nodeType: 'video',
          mode: 'first-last-frame',
          labelVi: 'Video từ khung đầu và cuối',
          labelEn: 'First-Last Frame',
          descVi: 'Chỉ định hai khung để tạo cảnh chuyển mượt',
          descEn: 'Generate transition clip from first & last frames',
          channel: 'image',
          sourceHandle,
          targetHandle: 'first_frame',
        },
        {
          id: 'down-video-ref2v',
          nodeType: 'video',
          mode: 'reference-to-video',
          labelVi: 'Video từ ảnh tham chiếu',
          labelEn: 'Reference to Video',
          descVi: 'Tạo video giữ nhất quán nhân vật và phong cách',
          descEn: 'Generate video preserving subject consistency',
          channel: 'image',
          sourceHandle,
          targetHandle: 'ref_image',
        },
        {
          id: 'down-image-i2i',
          nodeType: 'image',
          mode: 'image-to-image',
          labelVi: 'Ảnh thành ảnh / chỉnh sửa',
          labelEn: 'Image Edit / I2I',
          descVi: 'Vẽ lại, thay trang phục hoặc đổi góc nhìn từ ảnh này',
          descEn: 'Restyle or edit from this reference image',
          channel: 'image',
          sourceHandle,
          targetHandle: 'ref_image',
        },
        {
          id: 'down-image-upscale',
          nodeType: 'image',
          mode: 'upscale',
          labelVi: 'Phóng to ảnh độ nét cao',
          labelEn: 'Upscale Image',
          descVi: 'Tăng độ phân giải và độ sắc nét chi tiết',
          descEn: 'Upscale image clarity and resolution',
          channel: 'image',
          sourceHandle,
          targetHandle: 'ref_image',
        },
        {
          id: 'down-editor-still',
          nodeType: 'editor',
          labelVi: 'Đưa hình vào trình dựng',
          labelEn: 'Send Still to Editor',
          descVi: 'Đưa hình vào trình dựng để ghép thành phim',
          descEn: 'Add still image into the editor timeline',
          channel: 'image',
          sourceHandle,
          targetHandle: 'ref_image',
        },
        {
          id: 'down-director-ref',
          nodeType: 'director',
          mode: 'director',
          labelVi: 'Đạo diễn AI',
          labelEn: 'AI Director',
          descVi: 'Tự tách chuỗi nhiều cảnh quay dựa trên ảnh này',
          descEn: 'Plan multi-shot storyboard referencing this image',
          channel: 'image',
          sourceHandle,
          targetHandle: 'ref_image',
        },
        {
          id: 'down-text-from-image',
          nodeType: 'text',
          labelVi: 'Nút văn bản',
          labelEn: 'Text Node',
          descVi: 'Suy ngược câu lệnh hoặc viết tiếp cốt truyện từ ảnh này',
          descEn: 'Analyze image into prompt or continue story text',
          channel: 'image',
          sourceHandle,
          targetHandle: 'ref_image',
        },
        {
          id: 'down-script-from-image',
          nodeType: 'script',
          mode: 'chat',
          labelVi: 'Phân cảnh kịch bản',
          labelEn: 'Storyboard Script',
          descVi: 'Tách kịch bản phân cảnh dựa trên ảnh tham chiếu này',
          descEn: 'Generate storyboard script referencing this image',
          channel: 'image',
          sourceHandle,
          targetHandle: 'ref_image',
        },
        {
          id: 'down-stage3d-ref',
          nodeType: 'stage3d',
          labelVi: 'Phim trường ảo 3D',
          labelEn: '3D Director Stage',
          descVi: 'Dựng mô hình 3D và máy quay theo bố cục ảnh này',
          descEn: 'Stage 3D blocking & cameras from this reference',
          channel: 'image',
          sourceHandle,
          targetHandle: 'ref_image',
        },
      ];
    case 'video':
      return [
        {
          id: 'down-editor-video',
          nodeType: 'editor',
          labelVi: 'Đưa vào trình dựng',
          labelEn: 'Send to Editor',
          descVi: 'Thêm đoạn video vào dòng thời gian, hòa âm và xuất phim',
          descEn: 'Stitch clip with audio and subtitles in editor',
          channel: 'video',
          sourceHandle,
          targetHandle: 'video',
        },
        {
          id: 'down-video-extend',
          nodeType: 'video',
          mode: 'video-extend',
          labelVi: 'Viết tiếp video',
          labelEn: 'Extend Video',
          descVi: 'Tiếp nối chuyển động hiện tại để tạo cảnh sau',
          descEn: 'Extend motion beyond the end of this clip',
          channel: 'video',
          sourceHandle,
          targetHandle: 'video',
        },
        {
          id: 'down-video-v2v',
          nodeType: 'video',
          mode: 'video-to-video',
          labelVi: 'Vẽ lại video / V2V',
          labelEn: 'Video to Video',
          descVi: 'Giữ chuyển động và máy quay gốc, vẽ lại phong cách',
          descEn: 'Restyle video while preserving motion and framing',
          channel: 'video',
          sourceHandle,
          targetHandle: 'video',
        },
        {
          id: 'down-reference-video', nodeType: 'video', mode: 'reference-to-video',
          ...referenceLabels.mode, ...referenceLabels.videoInput,
          channel: 'video', sourceHandle, targetHandle: 'ref_video',
        },
        {
          id: 'down-video-lipsync',
          nodeType: 'video',
          mode: 'lipsync',
          labelVi: 'Khớp khẩu hình',
          labelEn: 'Lip-Sync',
          descVi: 'Dùng rãnh lồng tiếng để nhân vật khớp miệng',
          descEn: 'Sync character mouth movement with audio',
          channel: 'video',
          sourceHandle,
          targetHandle: 'video',
        },
        {
          id: 'down-video-upscale',
          nodeType: 'video',
          mode: 'upscale',
          labelVi: 'Phóng to video',
          labelEn: 'Upscale Video',
          descVi: 'Tăng độ phân giải và độ sắc nét video',
          descEn: 'Enhance video resolution and sharpness',
          channel: 'video',
          sourceHandle,
          targetHandle: 'video',
        },
        {
          id: 'down-text-from-video',
          nodeType: 'text',
          labelVi: 'Nút văn bản',
          labelEn: 'Text Node',
          descVi: 'Dựa vào video này để viết lời dẫn, câu lệnh hoặc mô tả',
          descEn: 'Write prompt or narration referencing this video',
          channel: 'video',
          sourceHandle,
          targetHandle: 'video',
        },
        {
          id: 'down-script-from-video',
          nodeType: 'script',
          mode: 'chat',
          labelVi: 'Phân cảnh kịch bản',
          labelEn: 'Storyboard Script',
          descVi: 'Dựa vào video này để tạo phân cảnh tiếp theo',
          descEn: 'Generate follow-up script referencing this video',
          channel: 'video',
          sourceHandle,
          targetHandle: 'video',
        },
        {
          id: 'down-audio-from-video',
          nodeType: 'audio',
          mode: 'text-to-sfx',
          labelVi: 'Âm thanh / nhạc nền',
          labelEn: 'Audio / SFX',
          descVi: 'Lồng tiếng, thêm nhạc hoặc hiệu ứng cho video này',
          descEn: 'Add voiceover, BGM, or SFX for this video',
          channel: 'video',
          sourceHandle,
          targetHandle: 'video',
        },
      ];
    case 'audio':
      return [
        {
          id: 'down-reference-audio', nodeType: 'video', mode: 'reference-to-video',
          ...referenceLabels.mode, ...referenceLabels.audioInput,
          channel: 'audio', sourceHandle, targetHandle: 'ref_audio',
        },
        {
          id: 'down-video-lipsync-audio',
          nodeType: 'video',
          mode: 'lipsync',
          labelVi: 'Điều khiển khẩu hình',
          labelEn: 'Drive Lip-Sync',
          descVi: 'Dùng giọng lồng này để khớp miệng nhân vật',
          descEn: 'Drive lip-sync on a talking video clip',
          channel: 'audio',
          sourceHandle,
          targetHandle: 'audio',
        },
        {
          id: 'down-editor-audio',
          nodeType: 'editor',
          labelVi: 'Đưa rãnh tiếng vào trình dựng',
          labelEn: 'Send Audio to Editor',
          descVi: 'Hòa vào dòng thời gian làm lồng tiếng, nhạc nền hoặc hiệu ứng',
          descEn: 'Mix voiceover, BGM or SFX into editor timeline',
          channel: 'audio',
          sourceHandle,
          targetHandle: 'audio',
        },
        {
          id: 'down-audio-ref',
          nodeType: 'audio',
          mode: 'text-to-speech',
          labelVi: 'Nút âm thanh',
          labelEn: 'Audio Node',
          descVi: 'Tiếp tục lồng tiếng hoặc hòa âm từ âm thanh này',
          descEn: 'Generate follow-up audio referencing this track',
          channel: 'audio',
          sourceHandle,
          targetHandle: 'audio',
        },
      ];
    case 'editor':
      return [
        {
          id: 'down-editor-upscale',
          nodeType: 'video',
          mode: 'upscale',
          labelVi: 'Nâng độ phân giải phim',
          labelEn: 'Upscale Final',
          descVi: 'Tăng chất lượng hình cho phim đã ghép',
          descEn: 'Upscale stitched final video resolution',
          channel: 'video',
          sourceHandle,
          targetHandle: 'video',
        },
        {
          id: 'down-editor-extend',
          nodeType: 'video',
          mode: 'video-extend',
          labelVi: 'Viết tiếp phim',
          labelEn: 'Extend Final',
          descVi: 'Kéo dài thêm cảnh ở cuối phim',
          descEn: 'Continue motion beyond the stitched video',
          channel: 'video',
          sourceHandle,
          targetHandle: 'video',
        },
      ];
    case 'stage3d':
      return [
        {
          id: 'down-stage3d-image',
          nodeType: 'image',
          mode: 'image-to-image',
          labelVi: 'Vẽ tinh góc máy (ảnh thành ảnh)',
          labelEn: 'Render Camera Frame',
          descVi: 'Vẽ khung chính điện ảnh theo bố cục và vị trí đứng 3D',
          descEn: 'Render cinematic keyframe from 3D camera framing',
          channel: 'image',
          sourceHandle,
          targetHandle: 'ref_image',
        },
        {
          id: 'down-stage3d-i2v',
          nodeType: 'video',
          mode: 'image-to-video',
          labelVi: 'Video từ góc máy',
          labelEn: 'Animate Camera View',
          descVi: 'Dùng hình góc máy 3D làm khung đầu để tạo video',
          descEn: 'Animate 3D stage camera view as first frame',
          channel: 'image',
          sourceHandle,
          targetHandle: 'first_frame',
        },
        {
          id: 'down-stage3d-flf',
          nodeType: 'video',
          mode: 'first-last-frame',
          labelVi: 'Video chuyển máy đầu cuối',
          labelEn: 'First-Last Camera Move',
          descVi: 'Nối góc máy đầu và cuối để chuyển máy mượt',
          descEn: 'Generate smooth camera transition between pins',
          channel: 'image',
          sourceHandle,
          targetHandle: 'first_frame',
        },
      ];
  }
}

const UNIVERSAL_DOWNSTREAM_ORDER: Array<{
  nodeType: NodeType;
  labelVi: string;
  labelEn: string;
  badge?: string;
}> = [
  { nodeType: 'text', labelVi: 'Văn bản', labelEn: 'Text' },
  { nodeType: 'image', labelVi: 'Hình ảnh', labelEn: 'Image' },
  { nodeType: 'video', labelVi: 'Video', labelEn: 'Video' },
  { nodeType: 'editor', labelVi: 'Trình dựng', labelEn: 'Editor' },
  { nodeType: 'stage3d', labelVi: 'Đạo diễn 3D', labelEn: '3D Director Stage', badge: 'NEW' },
  { nodeType: 'audio', labelVi: 'Âm thanh', labelEn: 'Audio' },
  { nodeType: 'script', labelVi: 'Kịch bản', labelEn: 'Script' },
  { nodeType: 'director', labelVi: 'Đạo diễn phân cảnh AI', labelEn: 'AI Director' },
];

function defaultModeForSpawn(
  anchorType: NodeType,
  targetType: NodeType,
  channel: PortChannel,
): string | undefined {
  if (targetType === 'video') {
    if (channel === 'video') return 'video-to-video';
    if (channel === 'audio') return 'lipsync';
    if (channel === 'image') return 'image-to-video';
    return 'text-to-video';
  }
  if (targetType === 'image') {
    return channel === 'image' ? 'image-to-image' : 'text-to-image';
  }
  if (targetType === 'audio') {
    return anchorType === 'video' || anchorType === 'editor' ? 'text-to-sfx' : 'text-to-speech';
  }
  if (targetType === 'script') return 'chat';
  if (targetType === 'director') return 'director';
  return undefined;
}

function defaultTargetHandleForChannel(channel: PortChannel): string {
  switch (channel) {
    case 'text':
      return 'prompt';
    case 'image':
      return 'ref_image';
    case 'video':
      return 'video';
    case 'audio':
      return 'audio';
  }
}

export function getUniversalQuickSpawnCatalog(
  anchorType: NodeType,
  direction: 'downstream' | 'upstream',
  handleId?: string | null,
  anchorMode?: string,
): UniversalQuickSpawnItem[] {
  const compatible = getQuickSpawnOptions(anchorType, direction, handleId, anchorMode);
  if (direction === 'upstream') {
    return compatible.map((opt) => ({ ...opt, disabled: false }));
  }

  const outPort = getNodeOutputPorts(anchorType)[0];
  const outChannel: PortChannel = outPort?.channel ?? 'text';
  const sourceHandle = outPort?.id ?? 'out_text';
  const whitelist = new Set(NODE_CONNECTION_WHITELIST[anchorType]);

  const primaryByType = new Map<NodeType, QuickSpawnOption>();
  for (const opt of compatible) {
    if (!primaryByType.has(opt.nodeType)) {
      primaryByType.set(opt.nodeType, opt);
    }
  }

  return UNIVERSAL_DOWNSTREAM_ORDER.map((entry) => {
    if (whitelist.has(entry.nodeType)) {
      const matched = primaryByType.get(entry.nodeType);
      if (matched) {
        return {
          ...matched,
          labelVi: entry.labelVi,
          labelEn: entry.labelEn,
          badge: entry.badge,
          disabled: false,
        };
      }
      return {
        id: `universal-${anchorType}-${entry.nodeType}`,
        nodeType: entry.nodeType,
        mode: defaultModeForSpawn(anchorType, entry.nodeType, outChannel),
        labelVi: entry.labelVi,
        labelEn: entry.labelEn,
        descVi: `Tạo ${entry.labelVi} từ nút hiện tại`,
        descEn: `Generate ${entry.labelEn} referencing this node`,
        channel: outChannel,
        sourceHandle,
        targetHandle: defaultTargetHandleForChannel(outChannel),
        badge: entry.badge,
        disabled: false,
      };
    }
    return {
      id: `universal-disabled-${anchorType}-${entry.nodeType}`,
      nodeType: entry.nodeType,
      labelVi: entry.labelVi,
      labelEn: entry.labelEn,
      descVi: 'Nút hiện tại không nối được với loại này',
      descEn: 'This node cannot connect directly to this target',
      channel: outChannel,
      badge: entry.badge,
      disabled: true,
      disabledReasonVi: `Chưa hỗ trợ nối từ nút hiện tại đến “${entry.labelVi}”`,
      disabledReasonEn: `Cannot connect directly to ${entry.labelEn}`,
    };
  });
}

import referenceLabels from './reference-labels.json' with { type: 'json' };
import type { NodeType } from './types.ts';

export type PortChannel = 'text' | 'image' | 'video' | 'audio';

export const NODE_CONNECTION_WHITELIST: Record<NodeType, readonly NodeType[]> = {
  text: ['text', 'image', 'video', 'stage3d', 'audio', 'script', 'director'],
  script: ['text', 'image', 'video', 'stage3d', 'audio', 'script', 'director'],
  director: ['text', 'image', 'video', 'stage3d', 'audio', 'script'],
  image: ['text', 'image', 'video', 'editor', 'stage3d', 'script', 'director'],
  stage3d: ['text', 'image', 'video', 'editor', 'stage3d', 'script', 'director'],
  video: ['text', 'video', 'editor', 'audio', 'script'],
  editor: ['text', 'video', 'editor', 'audio', 'script'],
  audio: ['video', 'editor', 'audio'],
};

export interface PortSpec {
  id: string;
  channel: PortChannel;
  labelVi: string;
  labelEn: string;
  multiple?: boolean;
}

export function getNodeInputPorts(nodeType: NodeType, mode?: string): PortSpec[] {
  const normalizedMode = (mode ?? '').trim().toLowerCase();

  switch (nodeType) {
    case 'text':
      return [
        { id: 'prompt', channel: 'text', labelVi: 'Câu lệnh', labelEn: 'Prompt', multiple: true },
        { id: 'ref_image', channel: 'image', labelVi: 'Ảnh tham chiếu', labelEn: 'Ref Image', multiple: true },
        { id: 'video', channel: 'video', labelVi: 'Video tham chiếu', labelEn: 'Ref Video', multiple: true },
      ];
    case 'script':
      return [
        { id: 'prompt', channel: 'text', labelVi: 'Ý tưởng/văn bản', labelEn: 'Brief', multiple: true },
        { id: 'ref_image', channel: 'image', labelVi: 'Ảnh tham chiếu', labelEn: 'Ref Image', multiple: true },
        { id: 'video', channel: 'video', labelVi: 'Video tham chiếu', labelEn: 'Ref Video', multiple: true },
      ];
    case 'director':
      return [
        { id: 'prompt', channel: 'text', labelVi: 'Truyện/chỉ dẫn', labelEn: 'Brief', multiple: true },
        { id: 'ref_image', channel: 'image', labelVi: 'Ảnh tham chiếu', labelEn: 'Reference Image', multiple: true },
      ];
    case 'image':
      if (
        normalizedMode === 'image-to-image' ||
        normalizedMode === 'image_to_image' ||
        normalizedMode === 'edit' ||
        normalizedMode === 'upscale' ||
        normalizedMode === 'multi_ref_i2i'
      ) {
        return [
          { id: 'ref_image', channel: 'image', labelVi: 'Ảnh tham chiếu', labelEn: 'Reference Image', multiple: true },
          { id: 'prompt', channel: 'text', labelVi: 'Câu lệnh', labelEn: 'Prompt', multiple: true },
        ];
      }
      return [
        { id: 'prompt', channel: 'text', labelVi: 'Câu lệnh', labelEn: 'Prompt', multiple: true },
        { id: 'ref_image', channel: 'image', labelVi: 'Ảnh tham chiếu', labelEn: 'Reference Image', multiple: true },
      ];
    case 'video':
      if (normalizedMode === 'first-last-frame' || normalizedMode === 'first_last_frame') {
        return [
          { id: 'first_frame', channel: 'image', labelVi: 'Khung đầu', labelEn: 'First Frame' },
          { id: 'last_frame', channel: 'image', labelVi: 'Khung cuối', labelEn: 'Last Frame' },
          { id: 'prompt', channel: 'text', labelVi: 'Câu lệnh', labelEn: 'Prompt', multiple: true },
        ];
      }
      if (
        normalizedMode === 'lipsync' ||
        normalizedMode === 'lip-sync' ||
        normalizedMode === 'lip_sync'
      ) {
        return [
          { id: 'video', channel: 'video', labelVi: 'Video', labelEn: 'Video' },
          { id: 'audio', channel: 'audio', labelVi: 'Lồng tiếng', labelEn: 'Audio' },
          { id: 'prompt', channel: 'text', labelVi: 'Câu lệnh', labelEn: 'Prompt', multiple: true },
        ];
      }
      if (
        normalizedMode === 'video-to-video' ||
        normalizedMode === 'video_to_video' ||
        normalizedMode === 'v2v'
      ) {
        return [
          { id: 'video', channel: 'video', labelVi: 'Video tham chiếu', labelEn: 'Reference video' },
          { id: 'ref_image', channel: 'image', labelVi: 'Ảnh tham chiếu phong cách', labelEn: 'Style Reference', multiple: true },
          { id: 'prompt', channel: 'text', labelVi: 'Câu lệnh', labelEn: 'Prompt', multiple: true },
        ];
      }
      if (
        normalizedMode === 'upscale' ||
        normalizedMode === 'video-extend' ||
        normalizedMode === 'extend' ||
        normalizedMode === 'video_extend'
      ) {
        return [
          { id: 'video', channel: 'video', labelVi: 'Video nguồn', labelEn: 'Source Video' },
          { id: 'prompt', channel: 'text', labelVi: 'Câu lệnh', labelEn: 'Prompt', multiple: true },
        ];
      }
      if (
        normalizedMode === 'reference-to-video' ||
        normalizedMode === 'reference_to_video' ||
        normalizedMode === 'ref2v'
      ) {
        return [
          { id: 'ref_image', channel: 'image', labelVi: 'Ảnh tham chiếu', labelEn: 'Reference Image', multiple: true },
          { id: 'ref_video', channel: 'video', ...referenceLabels.video, multiple: true },
          { id: 'ref_audio', channel: 'audio', ...referenceLabels.audio, multiple: true },
          { id: 'prompt', channel: 'text', labelVi: 'Câu lệnh', labelEn: 'Prompt', multiple: true },
        ];
      }
      return [
        { id: 'first_frame', channel: 'image', labelVi: 'Khung đầu', labelEn: 'First Frame' },
        { id: 'ref_image', channel: 'image', labelVi: 'Ảnh tham chiếu', labelEn: 'Reference Image', multiple: true },
        { id: 'prompt', channel: 'text', labelVi: 'Câu lệnh', labelEn: 'Prompt', multiple: true },
      ];
    case 'audio':
      return [
        { id: 'prompt', channel: 'text', labelVi: 'Lời thoại/văn bản', labelEn: 'Script/Text', multiple: true },
        { id: 'audio', channel: 'audio', labelVi: 'Âm thanh tham chiếu', labelEn: 'Ref Audio', multiple: true },
        { id: 'video', channel: 'video', labelVi: 'Video tham chiếu', labelEn: 'Ref Video', multiple: true },
      ];
    case 'editor':
      return [
        { id: 'video', channel: 'video', labelVi: 'Rãnh video', labelEn: 'Video Clips', multiple: true },
        { id: 'audio', channel: 'audio', labelVi: 'Rãnh âm thanh', labelEn: 'Audio Tracks', multiple: true },
        { id: 'ref_image', channel: 'image', labelVi: 'Ảnh tĩnh', labelEn: 'Stills', multiple: true },
      ];
    case 'stage3d':
      return [
        { id: 'prompt', channel: 'text', labelVi: 'Chỉ dẫn bối cảnh', labelEn: 'Stage Brief', multiple: true },
        { id: 'ref_image', channel: 'image', labelVi: 'Ảnh tham chiếu', labelEn: 'Reference Image', multiple: true },
      ];
  }
}

export function getNodeOutputPorts(nodeType: NodeType): PortSpec[] {
  switch (nodeType) {
    case 'text':
    case 'script':
    case 'director':
      return [
        { id: 'out_text', channel: 'text', labelVi: 'Văn bản ra', labelEn: 'Text Output', multiple: true },
      ];
    case 'image':
      return [
        { id: 'out_image', channel: 'image', labelVi: 'Ảnh ra', labelEn: 'Image Output', multiple: true },
      ];
    case 'stage3d':
      return [
        { id: 'out_image', channel: 'image', labelVi: 'Hình từ máy quay', labelEn: 'Camera View', multiple: true },
      ];
    case 'video':
    case 'editor':
      return [
        { id: 'out_video', channel: 'video', labelVi: 'Video ra', labelEn: 'Video Output', multiple: true },
      ];
    case 'audio':
      return [
        { id: 'out_audio', channel: 'audio', labelVi: 'Âm thanh ra', labelEn: 'Audio Output', multiple: true },
      ];
  }
}

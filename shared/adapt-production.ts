import { isPortraitRestricted } from './portrait-policy.ts';
import type { AdaptDraft, AdaptedCharacterSpec, AdaptedSceneSpec, AdaptedShotSpec } from './remake-types.ts';
import type { AdaptProductionSettings, CanvasEdge, CanvasNode, ModelDescriptor } from './types.ts';
import { canonicalizeImageMode, canonicalizeVideoMode, getActiveImageProfiles } from './model-capabilities.ts';
import { castVoices } from './speech-voices.ts';
import { sceneSound } from './scene-dialogue.ts';
import { preferredSceneModel, episodeLimitWarning, planShotTiming, shootingDurations, supportsTimedTakes } from './adapt-timing.ts';

export const LIVE_ACTION_STYLE = 'Live action · natural light, real sets, continuous movement';

export function liveGenre(genre: string) {
  return genre.replace(/comic|animation|animated|anime|cartoon|hoạt hình|truyện tranh/gi, 'live action');
}

export function supportsCastPortrait(model: ModelDescriptor, aspectRatio?: string) {
  if (model.available === false || (model.modality && model.modality !== 'image')) return false;
  if (model.supportedModes?.length && !model.supportedModes.some(mode => canonicalizeImageMode(mode) === 'text-to-image')) return false;
  const { profiles } = getActiveImageProfiles(model, 'text-to-image');
  return !aspectRatio || !profiles.length || profiles.some(p => p.aspectRatio === aspectRatio);
}

// Keep the studio and direct cast API consistent even when a workspace's
// model catalog is reordered or the preferred model is unavailable.
export function preferredAdaptImageModel(models: ModelDescriptor[], aspectRatio?: string) {
  const candidates = models.filter(m => supportsCastPortrait(m, aspectRatio));
  const preferred = ['opendesign:nano-banana-3', 'opendesign:gpt-image-2', 'opendesign:gpt-image-2.6-flare', 'opendesign:seedream-5.5'];
  return preferred.find(id => candidates.some(m => m.id === id)) ??
    candidates.find(m => m.id.startsWith('opendesign:'))?.id ?? candidates[0]?.id ?? '';
}

export function adaptationModels(models: ModelDescriptor[]) {
  const available = models.filter(m => m.available !== false);
  return {
    imageModel: available.filter(m => m.modality === 'image' && m.supportsReferenceImages !== false),
    // A reference-only generator cannot consume the first frame wired by adaptation.
    videoModel: available.filter(m => m.modality === 'video' && (m.supportedModes?.length
      ? m.supportedModes.some(mode => canonicalizeVideoMode(mode) === 'image-to-video')
      : m.supportsReferenceImages !== false)),
    audioModel: available.filter(m => m.modality === 'audio' &&
      (m.supportedModes?.includes('text-to-speech') ||
        (!m.supportedModes?.length && /tts|speech|voiceover/i.test(m.id)))),
  };
}

// Adaptation composes a new first frame from cast and scene assets. An
// eligible original portrait does not confer its trust on the edited frame.
export function hasLiveCast(draft?: Pick<AdaptDraft, 'visualStyle' | 'shots'> | null) {
  return draft?.visualStyle === LIVE_ACTION_STYLE && draft.shots.some(shot => shot.characterIds.length > 0);
}

export function editedPortraitRisk(model: ModelDescriptor | string, liveCast: boolean, direct?: boolean) {
  return liveCast && !direct && isPortraitRestricted(model);
}

// At script time the cast and take structure are unknown. Prefer models
// that can carry a recurring cast without losing dialogue or input support.
// A single continuous take may still use text-to-video, so recheck once
// the script and the actual frame path have been chosen.
export function recommendScriptVideo(models: ModelDescriptor[], liveAction: boolean, preferredId?: string) {
  if (liveAction) {
    const planned = { liveCast: true, requireFrames: true, preferredId };
    const anchored = recommendProductionVideo(models, { ...planned, requireAudio: true }) ??
      recommendProductionVideo(models, planned);
    if (anchored) return anchored;
  }
  return recommendProductionVideo(models, { preferredId });
}

// Resolve once for the whole script. Never switch an accepted plan at dispatch.
export function recommendProductionVideo(models: ModelDescriptor[], constraints: {
  durations?: number[]; direct?: boolean; requireFrames?: boolean; requireAudio?: boolean;
  excluded?: string[]; preferredId?: string; liveCast?: boolean;
} = {}) {
  const candidates = models.filter(m => {
    if (m.modality !== 'video' || m.available === false || constraints.excluded?.includes(m.id)) return false;
    if (editedPortraitRisk(m, !!constraints.liveCast, constraints.direct)) return false;
    if (constraints.direct && !supportsDirectVideo(m)) return false;
    if (constraints.requireFrames && !adaptationModels([m]).videoModel.length) return false;
    if (constraints.requireAudio && !m.supportsAudioOutput) return false;
    if (!constraints.durations) return true;
    const times = shootingDurations(m);
    return supportsTimedTakes(m) && constraints.durations.every(t => times.includes(t));
  });
  // Preserve an eligible previous choice before applying the anchored preference.
  const preferred = constraints.preferredId
    ? candidates.find(m => m.id === constraints.preferredId)
    : undefined;
  if (preferred) return preferred;
  // Prefer models that can reuse the same cast across separate takes.
  const anchored = adaptationModels(candidates).videoModel;
  const pool = !constraints.direct && anchored.length ? anchored : candidates;
  return preferredSceneModel(pool) ?? pool.find(m => supportsTimedTakes(m)) ?? pool[0];
}

export function readProduction(nodes: CanvasNode[]): AdaptProductionSettings {
  const saved = nodes.find(n => n.id === 'adapt-editor')?.data.adaptProduction;
  if (saved) return saved;
  const model = (type: string) => nodes.find(n => n.type === type && n.id.startsWith('adapt-'))?.data.model || '';
  // Projects created before native dialogue used separate voices and soft subtitles.
  return { imageModel: model('image'), videoModel: model('video'), audioModel: model('audio'),
    audioSyncMode: 'tts', burnSubtitles: false };
}

export function audioModeLocked(nodes: CanvasNode[]) {
  return nodes.some(n => /^adapt-shot-\d+-(vid|tts)$/.test(n.id) && Boolean(n.data.outputAssets?.length));
}

export function supportsDirectVideo(model?: ModelDescriptor): boolean {
  return model?.modality === 'video' && model.available !== false &&
    Boolean(model.supportedModes?.some(mode => mode.toLowerCase().replaceAll('_', '-') === 'text-to-video'));
}

// The same performer in separate renders needs a reusable portrait. A single
// uninterrupted performance can start directly without generating stills.
export function preferDirectScene(
  shots: Pick<AdaptedShotSpec, 'characterIds' | 'lines'>[], video?: ModelDescriptor, hasImageModel = true,
): boolean {
  if (!shots.some(s => s.lines !== undefined) || !supportsDirectVideo(video)) return false;
  if (!hasImageModel || !video?.supportedModes?.some(mode => canonicalizeVideoMode(mode) === 'image-to-video')) return true;
  const seen = new Set<string>();
  for (const shot of shots) {
    if (shot.characterIds.some(id => seen.has(id))) return false;
    for (const id of shot.characterIds) seen.add(id);
  }
  return true;
}

export function directVideoLocked(nodes: CanvasNode[]): boolean {
  return nodes.some(n => n.id.startsWith('adapt-') && ['image', 'video', 'editor'].includes(n.type) &&
    Boolean(n.data.inputAssets?.length || n.data.outputAssets?.length ||
      n.data.takeHistory?.some(t => t.outputAssets?.length) || n.data.status === 'completed'));
}

type Story = { characters: AdaptedCharacterSpec[]; shots: AdaptedShotSpec[]; scenes?: AdaptedSceneSpec[] };

function directPrompt(story: Story, shot: AdaptedShotSpec, motion: string, sceneName: string) {
  const scene = story.scenes?.find(s => s.id === shot.sceneId);
  const cast = story.characters.filter(c => shot.characterIds.includes(c.id));
  return [
    'Film one continuous live take that keeps each character\'s face, clothing and position in the scene. Use character references only for looks and clothing; ignore reference poses and studio backgrounds.',
    ...cast.map(c => c.name + ': ' + (c.visualPrompt || c.description)),
    'Scene reference (use only ambient light and spatial detail, ignore empty-set requirements): ' + (scene?.visualPrompt || scene?.description || sceneName),
    'Film the opening and performance below, in motion from the first frame. Show no reference sheets, collages, subtitles or text.',
    'Opening and composition: ' + [shot.camera, shot.visualPrompt].filter(Boolean).join(' '),
    'Performance: ' + motion,
  ].join('\n');
}

function dialoguePrompt(shot: AdaptedShotSpec, speaker: string, voice?: string) {
  const line = shot.dialogue.trim();
  if (!line) return shot.motionPrompt + '\nAmbient sound only: no dialogue, narration, subtitles or text.';
  const offscreen = /narrat|voice-?over|off-?screen|người dẫn|thuyết minh/i.test(speaker);
  return [shot.motionPrompt,
    `${speaker} ${offscreen ? 'narrates off screen in Vietnamese; no one in the picture opens their mouth' : 'says the following line in Vietnamese; only the speaker\'s mouth moves, in sync with the voice'}.`,
    `Voice and tone: ${voice?.trim() || 'natural and clear'}, with emotion following the action and setting.`,
    `Say it exactly once, word for word: “${line}”. Add no other dialogue, subtitles or text.`,
  ].join('\n');
}

// Apply to a fresh graph or to the latest revision of an existing one. Completed
// takes keep their source model. The production preferences govern future retakes.
export function configureProduction(
  graph: { nodes: CanvasNode[]; edges: CanvasEdge[] },
  story: Story,
  settings: AdaptProductionSettings,
  videoModel?: ModelDescriptor,
) {
  const { nodes, edges } = graph;
  const editor = nodes.find(n => n.id === 'adapt-editor');
  const script = nodes.find(n => n.id === 'adapt-script')?.data.scriptShots;
  if (!editor || !script) throw new Error('Thiếu kịch bản chuyển thể hoặc trình dựng, vui lòng mở lại dự án.');
  if (nodes.some(n => n.data.status === 'running' || n.data.status === 'queued')) throw new Error('Hãy đợi tác vụ hiện tại kết thúc rồi mới đổi mô hình.');
  const prev = readProduction(nodes);
  if (story.shots.some(shot => shot.lines) && (settings.audioSyncMode !== 'native' ||
      (prev.videoModel !== settings.videoModel && (!supportsTimedTakes(videoModel) ||
       story.shots.some(s => !shootingDurations(videoModel).includes(s.durationSec)))))) {
    throw new Error('Hãy chọn mô hình video hỗ trợ âm thanh gốc khi diễn liên tục và đúng thời lượng kịch bản.');
  }
  if (videoModel?.id === settings.videoModel && prev.videoModel !== settings.videoModel) {
    const projected = story.shots.reduce((sum, shot, i) => {
      const video = nodes.find(n => n.id === 'adapt-shot-' + (i + 1) + '-vid');
      const locked = video?.data.status === 'completed' || video?.data.outputAssets?.length;
      return sum + (locked ? video?.data.outputAssets?.[0]?.durationSec ?? video?.data.durationSec ?? shot.durationSec
        : planShotTiming(shot, videoModel).durationSec);
    }, 0);
    const warning = episodeLimitWarning(projected);
    if (warning) throw new Error(warning);
  }
  const switching = prev.audioSyncMode !== settings.audioSyncMode;
  if (switching && audioModeLocked(nodes)) throw new Error('Đã có video hoặc lồng tiếng, hãy quay lại từ bước tuyển vai và kịch bản để đổi chế độ âm thanh.');
  const direct = Boolean(settings.directVideo);
  const changePath = Boolean(prev.directVideo) !== direct;
  if (direct && (changePath || prev.videoModel !== settings.videoModel) &&
      (videoModel?.id !== settings.videoModel || !supportsDirectVideo(videoModel))) {
    throw new Error('Hãy chọn một mô hình khả dụng hỗ trợ rõ ràng văn bản thành video.');
  }
  if (changePath) {
    if (directVideoLocked(nodes) || (direct && story.characters.some(c => c.photoUrl || c.libraryItemId))) {
      throw new Error('Đã dùng ảnh tham chiếu nhân vật hoặc đã có hình, hãy giữ nguyên cách quay hiện tại.');
    }
    // Check the entire route before mutating anything. Do not discard custom canvas wiring.
    story.shots.forEach((_, i) => {
      const key = 'adapt-shot-' + (i + 1);
      const video = nodes.find(n => n.id === key + '-vid');
      const inputs = edges.filter(e => e.target === key + '-vid');
      const saved = video?.data.adaptImageInput;
      if (!video || !script.some(s => s.videoNodeId === video.id) || !nodes.some(n => n.id === key + '-img') ||
          (direct ? inputs.length !== 1 || inputs[0].source !== key + '-img' :
            inputs.length || !saved || saved.edge.source !== key + '-img' || saved.edge.target !== video.id ||
            edges.some(e => e.id === saved.edge.id))) {
        throw new Error('Đường nối khung đầu đã thay đổi, hãy kiểm tra trên canvas rồi mới đổi.');
      }
    });
  }
  if (prev.burnSubtitles !== settings.burnSubtitles && editor.data.outputAssets?.length) {
    editor.data.stale = true;
  }
  editor.data.adaptProduction = settings;
  const native = settings.audioSyncMode === 'native';
  editor.data.keepClipAudio = native;
  editor.data.burnSubtitles = settings.burnSubtitles;
  const speakers = story.shots.map(s => s.speakerName?.trim() ||
    story.characters.find(c => c.id === s.characterIds[0])?.name.trim() || 'Narrator');
  const voices = castVoices(settings.audioModel, [...story.characters, ...speakers.map(name => ({ name }))]);
  for (const n of nodes) {
    if (!n.id.startsWith('adapt-') || n.data.status === 'completed' || (direct && n.type === 'image')) continue;
    const model = n.type === 'image' ? settings.imageModel : n.type === 'video' ? settings.videoModel :
      n.type === 'audio' ? settings.audioModel : undefined;
    if (model && n.data.model !== model) {
      n.data.model = model;
      if (n.data.errorCode === 'tier_limit_exceeded') {
        delete n.data.errorCode;
        delete n.data.errorMessage;
        if (n.data.status === 'error') n.data.status = 'idle';
      }
      delete n.data.providerId;
      if (n.type === 'audio') n.data.voiceId = voices.get(n.data.speakerName || '');
    }
  }
  story.shots.forEach((shot, i) => {
    const key = 'adapt-shot-' + (i + 1);
    const video = nodes.find(n => n.id === key + '-vid');
    const spec = script.find(s => s.videoNodeId === video?.id);
    if (!video || !spec) return;
    if (videoModel?.id === settings.videoModel && prev.videoModel !== settings.videoModel &&
        video.data.status !== 'completed' && !video.data.outputAssets?.length) {
      const { durationSec } = planShotTiming(shot, videoModel);
      video.data.durationSec = durationSec;
      spec.durationSec = durationSec;
    }
    const name = speakers[i];
    const ttsId = key + '-tts';
    if (changePath || switching || video.data.generateAudio === undefined) {
      const motion = shot.lines ? [
        'Live action, filmed as one continuous performance in one location; keep characters, voices and space consistent across camera changes. ' + shot.durationSec + ' seconds.',
        ...story.characters.filter(c => shot.characterIds.includes(c.id)).map(c =>
          c.name + ': ' + (c.visualPrompt || c.description) + '. Voice: ' + c.voiceStyle),
        'Location: ' + (story.scenes?.find(s => s.id === shot.sceneId)?.visualPrompt || spec.scene),
        'Opening frame: ' + shot.visualPrompt, shot.camera, shot.motionPrompt, sceneSound(shot.lines),
      ].join('\n') : native ? dialoguePrompt(shot, name, story.characters.find(c => c.name.trim() === name)?.voiceStyle)
        : shot.motionPrompt;
      const saved = video.data.adaptImageInput;
      if (changePath) {
        if (direct) {
          const [edge] = edges.splice(edges.findIndex(e => e.target === video.id), 1);
          video.data.adaptImageInput = { edge, mode: video.data.mode, prompt: video.data.prompt,
            native: prev.audioSyncMode === 'native' };
          video.data.mode = 'text-to-video';
        } else if (saved) {
          edges.push(saved.edge);
          video.data.mode = saved.mode;
          delete video.data.adaptImageInput;
        }
        video.data.status = 'idle';
        delete video.data.errorMessage;
        delete video.data.errorCode;
      }
      video.data.generateAudio = native;
      video.data.prompt = shot.lines ? motion : direct ? directPrompt(story, shot, motion, spec.scene)
        : saved?.native === native ? saved.prompt ?? motion : motion;
    }
    if (native) {
      delete spec.audioNodeId;
      const at = nodes.findIndex(n => n.id === ttsId);
      if (at >= 0) nodes.splice(at, 1);
      for (let j = edges.length - 1; j >= 0; j--) {
        if (edges[j].source === ttsId || edges[j].target === ttsId) edges.splice(j, 1);
      }
    } else if (shot.dialogue.trim() && !nodes.some(n => n.id === ttsId)) {
      spec.audioNodeId = ttsId;
      nodes.push({
        id: ttsId, type: 'audio', position: { x: video.position.x, y: video.position.y + 150 },
        data: { label: 'S' + String(i + 1).padStart(2, '0') + ' Lồng tiếng · ' + name,
          speakerName: name, voiceId: voices.get(name), nodeType: 'audio', status: 'idle',
          model: settings.audioModel, audioTrackKind: 'voiceover', prompt: shot.dialogue, dialogueText: shot.dialogue },
      });
      edges.push({ id: 'edge-' + ttsId + '-' + editor.id, source: ttsId, target: editor.id });
    }
  });
}

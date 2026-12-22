// ElevenLabs through its hosted MCP server. A generation returns when it starts,
// so the job is followed by its flow and session ids.
import { NodeValidationError } from '../../shared/node-validation.ts';
import type { ModelDescriptor, ModelModality } from '../../shared/types.ts';
import { downloadMediaOutput } from './atlascloud.ts';
import { compatibleFetch, readCompatibleImage } from './compatible.ts';
import { McpAccount, nearest, pick, type Json } from './mcp-base.ts';

export const ELEVENLABS_ID = 'elevenlabs';
/** ElevenLabs has no app registration: the client id is the address of a published description. */
const CLIENT_URL = 'https://vnt87.github.io/rusty-vision/oauth/client.json';
const PORT = 53682;
let serverUrl = 'https://api.elevenlabs.io/v1/mcp';
let pollSeconds = 5;

export function setElevenLabsServerForTests(url = 'https://api.elevenlabs.io/v1/mcp', poll = 5) {
  serverUrl = url;
  pollSeconds = poll;
}

type Kind = 'image-generation' | 'video-generation' | 'tts' | 'sfx' | 'music';

const MODALITY: Record<Kind, ModelModality> = {
  'image-generation': 'image', 'video-generation': 'video', tts: 'audio', sfx: 'audio', music: 'audio',
};

/** Shown unless "Show all models" is on, besides each kind's default. */
const RECOMMENDED = new Set([
  'gpt-image-2.5-sunburst', 'gpt-image-2', 'gemini-3-pro-image', 'bytedance-seedream-5-pro', 'flux-3-image',
  'bytedance-seedance-v2.5', 'kling-3-pro', 'veo-3.1-generate-001',
  'eleven_v4', 'eleven_v3', 'eleven_multilingual_v2', 'eleven_flash_v2_5',
  'eleven_text_to_sound_v3', 'eleven_music_v2_5',
]);

/** Models that rework an existing file, which a plain generation cannot give them. */
const NEEDS_A_SOURCE = /upscale|bg-removal|background-removal|eraser|edit|extend|retake|lipsync|recast|motion-control|act-two|aleph|omnihuman|aurora|avatar|fabric|audio-to-video/;

interface Parameter { name: string; options?: Array<{ value: string | number }>; min_value?: number; max_value?: number }

interface Job { flowId: string; sessionIds: string[] }

export interface Voice { voice_id: string; name?: string; category?: string }

export class ElevenLabsAccount extends McpAccount {
  protected get service() {
    return {
      id: ELEVENLABS_ID, name: 'ElevenLabs', serverUrl, clientUrl: CLIENT_URL, port: PORT,
      scope: 'user_read text_to_speech flows image_video_generation',
    };
  }

  protected async balance() {
    const usage = await this.call('account_get_usage', {});
    const left = Number(usage.character_limit) - Number(usage.character_count);
    return { plan: usage.tier as string, ...(Number.isFinite(left) && { credits: left }) };
  }

  private async voices(signal?: AbortSignal): Promise<Voice[]> {
    return (await this.call('creative_list_voices', { page_size: 100 }, signal)).voices ?? [];
  }

  async listModels(opts: { showAll?: boolean; modality?: ModelModality; signal?: AbortSignal } = {}): Promise<ModelDescriptor[]> {
    if (opts.modality === 'text' || !await this.signedIn()) return [];
    const types: Json[] = (await this.call('creative_get_flow_node_types', {}, opts.signal)).node_types ?? [];
    const found = types.filter(type => Object.hasOwn(MODALITY, type.type)
      && (!opts.modality || MODALITY[type.type as Kind] === opts.modality));
    const voices = found.some(type => type.type === 'tts') ? await this.voices(opts.signal) : [];
    return found.flatMap(type => (type.available_models ?? [])
      .filter((model: Json) => !NEEDS_A_SOURCE.test(model.id)
        && (opts.showAll || model.id === type.default_model_id || RECOMMENDED.has(model.id)))
      .map((model: Json) => describe(model, type.type as Kind, model.id === type.default_model_id, voices)));
  }

  /** The options one model takes, so only values it accepts are sent. */
  private async parameters(kind: Kind, model: string, signal?: AbortSignal): Promise<Parameter[]> {
    return (await this.call('creative_get_model_schema', { node_type: kind, model_id: model }, signal)).parameters ?? [];
  }

  private async upload(flowId: string, input: string | Buffer, signal?: AbortSignal): Promise<string> {
    let source = await readCompatibleImage(input);
    if (typeof source === 'string') {
      const fetched = await downloadMediaOutput(source, { signal });
      source = await readCompatibleImage(fetched.buffer);
    }
    if (typeof source === 'string') throw new NodeValidationError('Cannot read source image.');
    const mime = `image/${source.format}`;
    const target = await this.call('creative_create_asset_upload', {
      name: `reference.${source.format}`, mime_type: mime, file_size: source.bytes.length,
    }, signal);
    const sent = await compatibleFetch(target.upload_url, {
      method: 'PUT', headers: { 'content-type': mime }, body: new Uint8Array(source.bytes), signal,
    });
    if (!sent.ok) throw new Error(`ElevenLabs upload failed (${sent.status}).`);
    const made = await this.call('creative_finalize_asset_upload', { asset_id: target.asset_id, flow_id: flowId }, signal);
    if (!made.node_id) throw new Error('ElevenLabs did not accept the uploaded image.');
    return made.node_id;
  }

  /** A flow holding the reference images, ready for a generation to use them. */
  private async references(images: (string | Buffer)[], signal?: AbortSignal) {
    if (!images.length) return {};
    const flowId = (await this.call('creative_create_flow', {}, signal)).flow_id;
    if (!flowId) throw new Error('ElevenLabs did not create a flow for the reference images.');
    const nodes = [];
    for (const image of images) nodes.push(await this.upload(flowId, image, signal));
    return { flow_id: flowId as string, connect_from: nodes };
  }

  private async submit(tool: string, args: Json, signal?: AbortSignal): Promise<Job> {
    const made = await this.call(tool, args, signal);
    const sessionIds: string[] = made.session_ids ?? (made.session_id ? [made.session_id] : []);
    if (!made.flow_id || !sessionIds.length) {
      throw new Error(`ElevenLabs did not start the job. ${made.text ?? made.error ?? ''}`.trim());
    }
    return { flowId: made.flow_id, sessionIds };
  }

  /** The finished file's URL, or neither field while the job still runs at the deadline. */
  private async wait(job: Job, deadlineMs: number, signal?: AbortSignal, progress?: (seconds: number) => void) {
    const started = Date.now();
    do {
      signal?.throwIfAborted();
      const answer = await this.call('creative_get_flow_run_status',
        { flow_id: job.flowId, session_ids: job.sessionIds }, signal);
      const done = answer.generations?.find((item: Json) => item.status === 'completed' && item.content_url);
      if (done) return { url: done.content_url as string };
      if (answer.all_completed || answer.has_failures) {
        const failed = answer.generations?.find((item: Json) => item.error || item.failure_reason);
        return { failed: String(failed?.error ?? failed?.failure_reason ?? 'ElevenLabs could not finish this generation.') };
      }
      progress?.(Math.round((Date.now() - started) / 1000));
      if (pollSeconds) {
        const pause = Number(answer.poll_after_seconds) || pollSeconds;
        await new Promise(resolve => setTimeout(resolve, pause * 1000));
      }
    } while (Date.now() - started < deadlineMs);
    return {};
  }

  private async result(job: Job, what: string, signal?: AbortSignal, progress?: (seconds: number) => void) {
    const done = await this.wait(job, 10 * 60_000, signal, progress);
    if (done.failed) throw new Error(done.failed);
    if (!done.url) throw new Error(`ElevenLabs is still working on this ${what}. Find it in your ElevenLabs flows (${job.flowId}).`);
    return { predictionId: idOf(job), output: await downloadMediaOutput(done.url, { signal }) };
  }

  async generateImage(req: {
    model: string; prompt: string; aspectRatio?: string; resolution?: string;
    referenceImages?: (string | Buffer)[]; signal?: AbortSignal; onProgress?: (seconds: number) => void;
  }) {
    const model = slugOf(req.model);
    const parameters = await this.parameters('image-generation', model, req.signal);
    const settings = {
      ...pick('aspect_ratio', req.aspectRatio, values(parameters, 'aspect_ratio')),
      ...pick('resolution', req.resolution?.toUpperCase(), values(parameters, 'resolution')),
    };
    const references = await this.references(req.referenceImages ?? [], req.signal);
    const job = await this.submit('creative_generate_image', {
      prompt: req.prompt, model_id: model, generations_count: 1,
      ...(Object.keys(settings).length && { model_parameters: settings }), ...references,
    }, req.signal);
    return this.result(job, 'image', req.signal, req.onProgress);
  }

  async generateAudio(req: {
    model: string; prompt: string; voice?: string; duration?: number; signal?: AbortSignal;
    beforeDispatch?: () => unknown; onProgress?: (seconds: number) => void;
  }) {
    const model = slugOf(req.model);
    const kind: Kind = model.includes('text_to_sound') ? 'sfx' : model.includes('music') ? 'music' : 'tts';
    let voiceId: string | undefined;
    if (kind === 'tts') {
      voiceId = req.voice?.trim();
      if (!voiceId) {
        const voices = await this.voices(req.signal);
        voiceId = (voices.find(voice => voice.category === 'premade') ?? voices[0])?.voice_id;
      }
      if (!voiceId) throw new NodeValidationError('No ElevenLabs voice is available. Add one to your account.');
    }
    const length = kind !== 'tts' && req.duration
      ? { duration_seconds: Math.min(kind === 'sfx' ? 30 : 600, Math.max(kind === 'sfx' ? 0.5 : 3, req.duration)) }
      : undefined;
    await req.beforeDispatch?.();
    const job = kind === 'tts'
      ? await this.submit('creative_generate_speech', {
          prompt: req.prompt, model_id: model, voice_id: voiceId, generations_count: 1,
        }, req.signal)
      : await this.submit('creative_generate_in_flow', {
          prompt: req.prompt, node_type: kind, model_id: model, generations_count: 1,
          ...(length && { model_parameters: length }),
        }, req.signal);
    return { voiceId, ...await this.result(job, 'audio', req.signal, req.onProgress) };
  }

  /** Submits a video and returns its job id without waiting, so the id can be saved first. */
  async startVideo(req: {
    model: string; prompt: string; duration?: number; aspectRatio?: string; resolution?: string;
    image?: string | Buffer; lastImage?: string | Buffer; referenceImages?: (string | Buffer)[]; signal?: AbortSignal;
  }) {
    const model = slugOf(req.model);
    if (req.lastImage) throw new NodeValidationError('ElevenLabs video does not take a last frame here yet.');
    const parameters = await this.parameters('video-generation', model, req.signal);
    const lengths = values(parameters, 'duration_secs')?.map(Number);
    const settings = {
      ...pick('aspect_ratio', req.aspectRatio, values(parameters, 'aspect_ratio')),
      ...pick('resolution', req.resolution, values(parameters, 'resolution')),
      ...(req.duration && parameters.some(item => item.name === 'duration_secs')
        && { duration_secs: nearest(req.duration, lengths) }),
    };
    const references = await this.references(
      [...new Set([req.image, ...req.referenceImages ?? []])].filter(item => item !== undefined), req.signal);
    return idOf(await this.submit('creative_generate_video', {
      prompt: req.prompt, model_id: model,
      ...(Object.keys(settings).length && { model_parameters: settings }), ...references,
    }, req.signal));
  }

  async finishVideo(id: string, signal?: AbortSignal, progress?: (seconds: number) => void) {
    const [flowId, ...sessionIds] = id.split(':');
    const done = await this.wait({ flowId, sessionIds }, 30 * 60_000, signal, progress);
    if (!done.url) return { failed: done.failed };
    return { buffer: (await downloadMediaOutput(done.url, { signal })).buffer };
  }
}

const slugOf = (model: string) => model.replace(/^elevenlabs:/, '');
const idOf = (job: Job) => [job.flowId, ...job.sessionIds].join(':');

function values(parameters: Parameter[], name: string) {
  return parameters.find(item => item.name === name)?.options?.map(option => String(option.value));
}

function describe(model: Json, kind: Kind, isDefault: boolean, voices: Voice[]): ModelDescriptor {
  const modality = MODALITY[kind];
  const name = String(model.name ?? model.id);
  return {
    id: `elevenlabs:${model.id}`,
    name,
    displayName: name,
    providerId: ELEVENLABS_ID,
    providerKind: 'mcp-account',
    modality,
    categories: kind === 'tts' ? ['text-to-speech'] : kind === 'sfx' ? ['text-to-sfx'] : kind === 'music' ? ['text-to-music'] : [],
    costTier: 'standard',
    supportsReferenceImages: modality === 'image' || modality === 'video',
    isDefault,
    ...(kind === 'tts' && voices.length && { capabilities: {
      voices: voices.map(voice => voice.voice_id),
      voiceNames: Object.fromEntries(voices.map(voice => [voice.voice_id, voice.name ?? voice.voice_id])),
    } }),
  };
}

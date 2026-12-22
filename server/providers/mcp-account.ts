// Magnific through its hosted MCP server.
import { NodeValidationError } from '../../shared/node-validation.ts';
import type { ModelDescriptor, ModelModality } from '../../shared/types.ts';
import { downloadMediaOutput } from './atlascloud.ts';
import { compatibleFetch, readCompatibleImage } from './compatible.ts';
import { McpAccount, nearest, pick, type Json } from './mcp-base.ts';

export const MAGNIFIC_ID = 'magnific';
let serverUrl = 'https://mcp.magnific.com';
let pollSeconds = 40;

export function setMagnificServerForTests(url = 'https://mcp.magnific.com', poll = 40) {
  serverUrl = url;
  pollSeconds = poll;
}

export class MagnificAccount extends McpAccount {
  protected get service() {
    return { id: MAGNIFIC_ID, name: 'Magnific', serverUrl };
  }

  protected async balance() {
    const balance = await this.call('account_balance', {});
    return { plan: balance.plan?.productName as string, credits: balance.credits?.available as number };
  }

  private async catalog(modality: 'image' | 'video', signal?: AbortSignal): Promise<CatalogRow[]> {
    if (modality === 'image') return (await this.call('images_models_list', {}, signal)).models ?? [];
    return parseModelText((await this.call('video_models_list', {}, signal)).text ?? '');
  }

  async listModels(opts: { showAll?: boolean; modality?: ModelModality; signal?: AbortSignal } = {}): Promise<ModelDescriptor[]> {
    if (opts.modality === 'text' || opts.modality === 'audio' || !await this.signedIn()) return [];
    const kinds = opts.modality ? [opts.modality as 'image' | 'video'] : ['image', 'video'] as const;
    const lists = await Promise.all(kinds.map(async kind => (await this.catalog(kind, opts.signal))
      .filter(row => row.available !== false && (opts.showAll || row.agentRecommendation !== undefined))
      .map(row => describe(row, kind))));
    return lists.flat();
  }

  private async upload(input: string | Buffer, signal?: AbortSignal): Promise<string> {
    let source = await readCompatibleImage(input);
    if (typeof source === 'string') {
      const fetched = await downloadMediaOutput(source, { signal });
      source = await readCompatibleImage(fetched.buffer);
    }
    if (typeof source === 'string') throw new NodeValidationError('Cannot read source image.');
    const mimeType = `image/${source.format}`;
    const target = await this.call('creations_request_upload', { mimeType }, signal);
    const sent = await compatibleFetch(target.proxyUploadUrl, {
      method: 'PUT', headers: { 'content-type': mimeType }, body: new Uint8Array(source.bytes), signal,
    });
    if (!sent.ok) throw new Error(`Magnific upload failed (${sent.status}).`);
    const made = await this.call('creations_finalize_upload', { path: target.path }, signal);
    const identifier = made.identifier ?? made.results?.[0]?.identifier;
    if (!identifier) throw new Error('Magnific did not accept the uploaded image.');
    return identifier;
  }

  private async submit(tool: 'images_generate' | 'video_generate', args: Json, signal?: AbortSignal) {
    const made = await this.call(tool, args, signal);
    const creation = made.creation ?? made.creations?.[0];
    if (!creation?.identifier) throw new Error(`Magnific did not start the job. ${made.instruction ?? made.text ?? ''}`.trim());
    return creation.identifier as string;
  }

  /** The finished file's URL, or undefined while the job still runs at the deadline. */
  private async wait(id: string, deadlineMs: number, signal?: AbortSignal, progress?: (seconds: number) => void) {
    const started = Date.now();
    do {
      signal?.throwIfAborted();
      const asked = Date.now();
      const answer = await this.call('creations_wait', { creationIdentifiers: [id], timeoutSeconds: pollSeconds }, signal);
      const row = answer.results?.find((item: Json) => item.identifier === id);
      if (row?.status === 'completed') {
        const url = row.results?.url ?? row.results?.[0]?.url;
        if (!url) throw new Error('Magnific finished without a file.');
        return { url: url as string };
      }
      if (row && (answer.allTerminal || /fail|error|cancel|reject|moderat/i.test(row.status))) {
        return { failed: String(row.failureReason ?? `Magnific job ${row.status}.`) };
      }
      progress?.(Math.round((Date.now() - started) / 1000));
      // The server normally holds the request open; do not spin if it answers at once.
      if (Date.now() - asked < 1000 && pollSeconds) await new Promise(done => setTimeout(done, 3000));
    } while (Date.now() - started < deadlineMs);
    return {};
  }

  async generateImage(req: {
    model: string; prompt: string; aspectRatio?: string; resolution?: string;
    referenceImages?: (string | Buffer)[]; signal?: AbortSignal; onProgress?: (seconds: number) => void;
  }) {
    const slug = slugOf(req.model);
    const row = (await this.catalog('image', req.signal)).find(item => item.slug === slug);
    const references = [];
    for (const image of req.referenceImages ?? []) {
      references.push({ type: 'image', identifier: await this.upload(image, req.signal) });
    }
    const id = await this.submit('images_generate', {
      prompt: req.prompt, count: 1, mode: slug,
      ...pick('aspectRatio', req.aspectRatio, row?.aspectRatios),
      ...pick('resolution', req.resolution?.toLowerCase(), row?.resolutions),
      ...(references.length && { references }),
    }, req.signal);
    const done = await this.wait(id, 10 * 60_000, req.signal, req.onProgress);
    if (done.failed) throw new Error(done.failed);
    if (!done.url) throw new Error(`Magnific is still working on this image. Find it in your Magnific creations (${id}).`);
    return { predictionId: id, output: await downloadMediaOutput(done.url, { signal: req.signal }) };
  }

  /** Submits a video and returns its job id without waiting, so the id can be saved first. */
  async startVideo(req: {
    model: string; prompt: string; duration?: number; aspectRatio?: string; resolution?: string; generateAudio?: boolean;
    image?: string | Buffer; lastImage?: string | Buffer; referenceImages?: (string | Buffer)[]; signal?: AbortSignal;
  }) {
    const slug = slugOf(req.model);
    const row = (await this.catalog('video', req.signal)).find(item => item.slug === slug);
    if (!row) throw new NodeValidationError('This Magnific video model is no longer listed. Choose another one.');
    const duration = nearest(req.duration ?? 5, row.durations?.map(Number));
    const aspectRatio = req.aspectRatio && row.aspectRatios?.includes(req.aspectRatio) ? req.aspectRatio : row.aspectRatios?.[0];
    const resolution = [req.resolution, '720p'].find(value => value && row.resolutions?.includes(value)) ?? row.resolutions?.[0];
    const keyframes: Json = {};
    if (req.image) keyframes.start = { type: 'image', url: await this.upload(req.image, req.signal) };
    if (req.lastImage) keyframes.end = { type: 'image', url: await this.upload(req.lastImage, req.signal) };
    const references = [];
    for (const image of req.referenceImages ?? []) {
      if (image === req.image || image === req.lastImage) continue;
      references.push({ type: 'image', url: await this.upload(image, req.signal) });
    }
    return this.submit('video_generate', {
      slug, prompt: req.prompt, duration,
      ...(aspectRatio && { aspectRatio }), ...(resolution && { resolution }),
      ...((keyframes.start || keyframes.end) && { keyframes }),
      ...(references.length && { references }),
      ...(req.generateAudio !== undefined && { withSoundEffects: req.generateAudio }),
    }, req.signal);
  }

  async finishVideo(id: string, signal?: AbortSignal, progress?: (seconds: number) => void) {
    const done = await this.wait(id, 30 * 60_000, signal, progress);
    if (!done.url) return { failed: done.failed };
    return { buffer: (await downloadMediaOutput(done.url, { signal })).buffer };
  }
}

const slugOf = (model: string) => model.replace(/^magnific:/, '');

export interface CatalogRow {
  slug: string;
  name?: string;
  available?: boolean;
  agentRecommendation?: unknown;
  supportsReferences?: boolean;
  aspectRatios?: string[];
  resolutions?: string[];
  durations?: (string | number)[];
}

function describe(row: CatalogRow, modality: 'image' | 'video'): ModelDescriptor {
  return {
    id: `magnific:${row.slug}`,
    name: row.name ?? row.slug,
    displayName: row.name ?? row.slug,
    providerId: MAGNIFIC_ID,
    providerKind: 'mcp-account',
    modality,
    categories: [],
    costTier: 'standard',
    supportsReferenceImages: row.supportsReferences === true,
    isDefault: row.slug === 'auto',
  };
}

// The video list arrives as indented text rather than JSON. Only each model's
// own top-level fields are needed.
export function parseModelText(text: string): CatalogRow[] {
  return text.split(/\n(?=  - slug:)/).flatMap(block => {
    const slug = /^  - slug: (\S+)/.exec(block)?.[1];
    if (!slug) return [];
    const row: Record<string, unknown> = { slug };
    for (const [, key, list, value] of block.matchAll(/^    (\w+)(\[\d+\])?:(.*)$/gm)) {
      const clean = (raw: string) => raw.trim().replace(/^"(.*)"$/, '$1');
      row[key] = list ? value.split(',').map(clean).filter(Boolean)
        : value.trim() === 'true' ? true : value.trim() === 'false' ? false
        : value.trim() ? clean(value) : {};
    }
    return [row as unknown as CatalogRow];
  });
}

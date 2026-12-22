import { BRAND } from '../../shared/brand.ts';
import { loadGraphModels, type BlockedNode } from './account-models.ts';
import type { ProviderService } from '../providers/store.ts';
import { AsyncLocalStorage } from 'node:async_hooks';
import { randomUUID } from 'node:crypto';
import { existsSync } from 'node:fs';
import { mkdir, readFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { isWorkflowSource } from '../../shared/node-validation.ts';
import { isInteractiveWorkflowTemplate } from '../../shared/interactive-cms.ts';
import { ensureNonOverlappingLayout } from '../../shared/canvas-graph.ts';
import type {
  AspectRatio,
  CanvasDocument,
  CanvasEdge,
  CanvasNode,
  ProjectMetadata,
  WorkflowTemplate,
} from '../../shared/types.ts';
import { storedNodes } from './asset-paths.ts';
import { importCanvasFromZip, importProjectZip } from './archive.ts';
import { PrismTemplateCatalog, type PrismTemplateCatalogOptions, type PrismTemplateCatalogStatus } from './prism-templates.ts';
import { ProjectStore, writeJsonAtomic } from './store.ts';
import { createInteractivePrismCatalog, listInteractiveWorkflowTemplates, listInteractiveWorkflowTemplatesWithStatus, localizeWorkflowTemplate } from './templates-interactive.ts';

export const BUILTIN_WORKFLOW_TEMPLATES: WorkflowTemplate[] = [
  {
    id: 'tpl-short-drama-9x16',
    name: '9:16 urban mystery short drama',
    description:
      'Break a one-line idea into three storyboard acts, chaining Nano Banana 3 keyframes, MiniMax H3 video at a tenth of the price, Gemini TTS dialogue and a vertical final cut.',
    category: 'short-drama',
    aspectRatio: '9:16',
    tags: ['short-drama', 'ai-director', '1/10-cost'],
    builtin: true,
    createdAt: '2026-01-01T00:00:00.000Z',
    nodes: [
      {
        id: 'n-premise',
        type: 'text',
        position: { x: 80, y: 240 },
        data: {
          label: 'Story outline',
          nodeType: 'text',
          status: 'idle',
          prompt:
            'A rainy neon night. Detective Lam takes a call from a secret informant on a rooftop and has three minutes to reach the old pier and intercept an encrypted chip.',
          presets: {
            styleId: 'style-cinematic-neon',
            paletteId: 'palette-teal-amber',
            compositionId: 'comp-vertical-rule-thirds',
          },
        },
      },
      {
        id: 'n-director',
        type: 'director',
        position: { x: 560, y: 240 },
        data: {
          label: 'AI director desk',
          nodeType: 'director',
          status: 'idle',
          model: 'deepseek-ai/deepseek-v4.1-flash',
          aspectRatio: '9:16',
          autoCreateWorkflow: true,
          prompt: 'Break this into 3 high-conflict vertical short drama shots, keeping Lam and the black coat consistent.',
        },
      },
      {
        id: 'n-keyframe-1',
        type: 'image',
        position: { x: 1100, y: 80 },
        data: {
          label: 'Opening keyframe',
          nodeType: 'image',
          status: 'idle',
          model: 'google/nano-banana-3/text-to-image',
          aspectRatio: '9:16',
          prompt:
            'Vertical 9:16 cinematic film still, East Asian detective in black trench coat standing on wet neon rooftop in rain, teal and amber reflections, 35mm lens',
        },
      },
      {
        id: 'n-clip-1',
        type: 'video',
        position: { x: 1510, y: 80 },
        data: {
          label: 'Shot 1 video · H3',
          nodeType: 'video',
          status: 'idle',
          model: 'minimax/h3-developer/image-to-video',
          aspectRatio: '9:16',
          resolution: '720p',
          durationSec: 5,
          prompt: 'Slow dolly-in toward the detective as rain falls across neon lights.',
        },
      },
      {
        id: 'n-tts-1',
        type: 'audio',
        position: { x: 1510, y: 700 },
        data: {
          label: 'Character voiceover',
          nodeType: 'audio',
          status: 'idle',
          model: 'google/gemini-2.5-flash-tts',
          mode: 'text-to-speech',
          voiceId: 'Fenrir',
          speakerVoice: 'Fenrir',
          audioTrackKind: 'voiceover',
          dialogueText: 'We only have thirty seconds. Tell me who has the chip.',
          prompt: 'We only have thirty seconds. Tell me who has the chip.',
        },
      },
      {
        id: 'n-editor',
        type: 'editor',
        position: { x: 2010, y: 200 },
        data: {
          label: 'Vertical final cut',
          nodeType: 'editor',
          status: 'idle',
          aspectRatio: '9:16',
          resolution: '1080p',
          fps: 24,
        },
      },
    ],
    edges: [
      { id: 'e-1', source: 'n-premise', target: 'n-director' },
      { id: 'e-2', source: 'n-director', target: 'n-keyframe-1' },
      { id: 'e-3', source: 'n-keyframe-1', target: 'n-clip-1' },
      { id: 'e-4', source: 'n-director', target: 'n-tts-1' },
      { id: 'e-5', source: 'n-clip-1', target: 'n-editor' },
      { id: 'e-6', source: 'n-tts-1', target: 'n-editor' },
    ],
  },
  {
    id: 'tpl-comic-changan-16x9',
    name: '16:9 cyber historical motion comic',
    description:
      'Turn a script into cyber historical comic panels (GPT Image 2.5 / Nano Banana 3), then combine MAGI-2 / H3 motion and TTS voiceover into a 16:9 motion comic.',
    category: 'comic-drama',
    aspectRatio: '16:9',
    tags: ['motion-comic', 'cyber-historical', 'Toonflow'],
    builtin: true,
    createdAt: '2026-01-01T00:00:00.000Z',
    nodes: [
      {
        id: 'c-script',
        type: 'script',
        position: { x: 80, y: 360 },
        data: {
          label: 'Motion comic script',
          nodeType: 'script',
          status: 'idle',
          model: 'deepseek-ai/deepseek-v4.1-flash',
          prompt:
            'Night over cyber Chang\'an. Swordswoman Thanh stands under the holographic Vermilion Gate and draws a bronze-veined blade that scatters the drone swarm.',
          presets: {
            styleId: 'style-guofeng-cyber-comic',
            paletteId: 'palette-ink-crimson-gold',
          },
        },
      },
      {
        id: 'c-panel-1',
        type: 'image',
        position: { x: 620, y: 80 },
        data: {
          label: 'Comic panel 1',
          nodeType: 'image',
          status: 'idle',
          model: 'openai/gpt-image-2.5-flare/text-to-image',
          aspectRatio: '16:9',
          prompt:
            'Cyber guofeng motion comic panel, swordsman in dark ink embroidered Tang robe with cybernetic forearm beneath holographic Vermilion Gate lanterns, crisp ink linework',
        },
      },
      {
        id: 'c-panel-2',
        type: 'image',
        position: { x: 620, y: 440 },
        data: {
          label: 'Comic panel 2',
          nodeType: 'image',
          status: 'idle',
          model: 'google/nano-banana-3/text-to-image',
          aspectRatio: '16:9',
          prompt:
            'Dynamic wide-angle comic panel, bronze-glowing jian sword slashing holographic rain droplets in neon Tang dynasty night street',
        },
      },
      {
        id: 'c-vid-1',
        type: 'video',
        position: { x: 1240, y: 80 },
        data: {
          label: 'Motion clip 1',
          nodeType: 'video',
          status: 'idle',
          model: 'minimax/h3-developer/image-to-video',
          aspectRatio: '16:9',
          durationSec: 5,
          prompt: 'Wind blowing robe and lanterns swaying, subtle parallax camera push-in.',
        },
      },
      {
        id: 'c-vid-2',
        type: 'video',
        position: { x: 1240, y: 440 },
        data: {
          label: 'Motion clip 2 · MAGI-2',
          nodeType: 'video',
          status: 'idle',
          model: 'sand-ai/magi-2/image-to-video',
          aspectRatio: '16:9',
          durationSec: 5,
          prompt: 'Sword light arc sweeps across frame with glowing ember sparks.',
        },
      },
      {
        id: 'c-tts',
        type: 'audio',
        position: { x: 1240, y: 800 },
        data: {
          label: 'Narration',
          nodeType: 'audio',
          status: 'idle',
          model: 'google/gemini-2.5-flash-tts',
          mode: 'text-to-speech',
          voiceId: 'Puck',
          speakerVoice: 'Puck',
          audioTrackKind: 'voiceover',
          dialogueText: 'However strict the city ban, it cannot hold back this strike in the night.',
          prompt: 'However strict the city ban, it cannot hold back this strike in the night.',
        },
      },
      {
        id: 'c-editor',
        type: 'editor',
        position: { x: 1860, y: 360 },
        data: {
          label: 'Motion comic editor',
          nodeType: 'editor',
          status: 'idle',
          aspectRatio: '16:9',
          resolution: '1080p',
        },
      },
    ],
    edges: [
      { id: 'ce-1', source: 'c-script', target: 'c-panel-1' },
      { id: 'ce-2', source: 'c-script', target: 'c-panel-2' },
      { id: 'ce-3', source: 'c-panel-1', target: 'c-vid-1' },
      { id: 'ce-4', source: 'c-panel-2', target: 'c-vid-2' },
      { id: 'ce-5', source: 'c-script', target: 'c-tts' },
      { id: 'ce-6', source: 'c-vid-1', target: 'c-editor' },
      { id: 'ce-7', source: 'c-vid-2', target: 'c-editor' },
      { id: 'ce-8', source: 'c-tts', target: 'c-editor' },
    ],
  },
  {
    id: 'tpl-digital-human-lipsync',
    name: 'Talking presenter lip-sync',
    description:
      'Generate a moving plate from a presenter portrait plus TTS dialogue, feed both into the veed/lipsync node and export the synced film.',
    category: 'lipsync',
    aspectRatio: '9:16',
    tags: ['presenter', 'voice', 'Lip-Sync', 'announcement'],
    builtin: true,
    createdAt: '2026-01-01T00:00:00.000Z',
    nodes: [
      {
        id: 'l-portrait',
        type: 'image',
        position: { x: 80, y: 120 },
        data: {
          label: 'Presenter portrait',
          nodeType: 'image',
          status: 'idle',
          model: 'google/nano-banana-3/text-to-image',
          aspectRatio: '9:16',
          prompt:
            'Studio medium close-up portrait of friendly East Asian creative director in minimalist dark blazer, soft key light, looking straight at camera, vertical 9:16',
        },
      },
      {
        id: 'l-base-video',
        type: 'video',
        position: { x: 490, y: 80 },
        data: {
          label: 'Natural motion plate',
          nodeType: 'video',
          status: 'idle',
          model: 'minimax/h3-developer/image-to-video',
          aspectRatio: '9:16',
          durationSec: 5,
          prompt: 'Natural subtle breathing, blinking, gentle head nod toward camera.',
        },
      },
      {
        id: 'l-tts',
        type: 'audio',
        position: { x: 490, y: 700 },
        data: {
          label: 'Spoken lines TTS',
          nodeType: 'audio',
          status: 'idle',
          model: 'google/gemini-2.5-flash-tts',
          mode: 'text-to-speech',
          voiceId: 'Kore',
          speakerVoice: 'Kore',
          audioTrackKind: 'voiceover',
          dialogueText: `Hello, and welcome to ${BRAND.displayName}, where film-grade short drama costs a tenth as much.`,
          prompt: `Hello, and welcome to ${BRAND.displayName}, where film-grade short drama costs a tenth as much.`,
        },
      },
      {
        id: 'l-lipsync',
        type: 'video',
        position: { x: 990, y: 200 },
        data: {
          label: 'Lip-Sync',
          nodeType: 'video',
          status: 'idle',
          model: 'veed/lipsync',
          mode: 'lipsync',
          aspectRatio: '9:16',
          prompt: 'Synchronize presenter lip movement cleanly to voiceover track.',
        },
      },
      {
        id: 'l-editor',
        type: 'editor',
        position: { x: 1400, y: 200 },
        data: {
          label: 'Export film',
          nodeType: 'editor',
          status: 'idle',
          aspectRatio: '9:16',
          resolution: '1080p',
        },
      },
    ],
    edges: [
      { id: 'le-1', source: 'l-portrait', target: 'l-base-video' },
      { id: 'le-2', source: 'l-base-video', target: 'l-lipsync' },
      { id: 'le-3', source: 'l-tts', target: 'l-lipsync' },
      { id: 'le-4', source: 'l-lipsync', target: 'l-editor' },
    ],
  },
  {
    id: 'tpl-ab-compare-h3-happywan',
    name: 'H3 vs HappyWan same-shot comparison',
    description:
      'Fork one keyframe into MiniMax H3 Dev ($0.015/s) and Alibaba HappyWan ($0.045/s) for a blind A/B test of motion and cost.',
    category: 'commercial',
    aspectRatio: '9:16',
    tags: ['A/B', 'MiniMax H3', 'HappyWan', 'model-choice'],
    builtin: true,
    createdAt: '2026-01-01T00:00:00.000Z',
    nodes: [
      {
        id: 'ab-prompt',
        type: 'text',
        position: { x: 80, y: 420 },
        data: {
          label: 'Shot idea',
          nodeType: 'text',
          status: 'idle',
          prompt:
            'Cyberpunk neon alley in heavy rain, glowing holographic signage reflecting on wet asphalt, dramatic camera push-in.',
        },
      },
      {
        id: 'ab-keyframe',
        type: 'image',
        position: { x: 560, y: 260 },
        data: {
          label: 'Base keyframe',
          nodeType: 'image',
          status: 'idle',
          model: 'google/nano-banana-3/text-to-image',
          aspectRatio: '9:16',
          prompt:
            'Vertical 9:16 cyberpunk alley in rain, glowing cyan and amber neon signs, wet pavement reflections, cinematic composition',
        },
      },
      {
        id: 'ab-h3',
        type: 'video',
        position: { x: 970, y: 80 },
        data: {
          label: 'Option A · MiniMax H3 Dev',
          nodeType: 'video',
          status: 'idle',
          model: 'minimax/h3-developer/image-to-video',
          aspectRatio: '9:16',
          durationSec: 5,
          prompt: 'Smooth cinematic dolly forward, shimmering neon rain puddles.',
        },
      },
      {
        id: 'ab-happywan',
        type: 'video',
        position: { x: 970, y: 700 },
        data: {
          label: 'Option B · HappyWan',
          nodeType: 'video',
          status: 'idle',
          model: 'alibaba/happywan/image-to-video',
          aspectRatio: '9:16',
          durationSec: 5,
          prompt: 'Smooth cinematic dolly forward, shimmering neon rain puddles.',
        },
      },
    ],
    edges: [
      { id: 'abe-1', source: 'ab-prompt', target: 'ab-keyframe' },
      { id: 'abe-2', source: 'ab-keyframe', target: 'ab-h3' },
      { id: 'abe-3', source: 'ab-keyframe', target: 'ab-happywan' },
    ],
  },
];

export function getTemplatesFilePath(): string {
  return (
    process.env.OPENTV_TEMPLATES_PATH?.trim() ||
    path.join(os.homedir(), '.opentv', 'templates.json')
  );
}

function buildRemixDirectorNode(template: WorkflowTemplate): CanvasNode {
  const parts: string[] = [];
  if (template.creationPrompt?.trim()) {
    parts.push(template.creationPrompt.trim());
  } else {
    parts.push(`Recreate a short in the style of the template “${template.name}” (aspect ratio ${template.aspectRatio ?? '9:16'}).`);
    if (template.description?.trim()) parts.push(template.description.trim());
    if (template.beats?.length) {
      parts.push(
        'Reference shot rhythm:\n' +
          template.beats
            .map((b, idx) => `${idx + 1}. ${b.title}${b.description ? `: ${b.description}` : ''}`)
            .join('\n'),
      );
    }
  }
  return {
    id: `node-${randomUUID().slice(0, 8)}`,
    type: 'director',
    position: { x: 160, y: 160 },
    data: {
      label: `AI director desk · ${template.name}`.slice(0, 60),
      nodeType: 'director',
      status: 'idle',
      prompt: parts.join('\n\n'),
      aspectRatio: template.aspectRatio ?? '9:16',
      autoCreateWorkflow: true,
    },
  };
}

async function cloneAndRemapTemplateGraph(template: WorkflowTemplate, providers?: ProviderService, aspectRatio = template.aspectRatio) {
  if (template.nodes.length === 0) {
    const directorNode = buildRemixDirectorNode(template);
    const routing = providers ? await loadGraphModels(providers, [{ ...directorNode.data, type: directorNode.type }]) : undefined;
    routing?.bind(directorNode.type, directorNode.data, true, true);
    return { nodes: [directorNode], edges: [] as CanvasEdge[], ...routing?.report([directorNode]) };
  }
  const routing = template.builtin && providers
    ? await loadGraphModels(
        providers,
        template.nodes.map((node) => ({ ...node.data, type: node.type })),
      )
    : undefined;
  const idMap = new Map<string, string>();
  const nodes: CanvasNode[] = template.nodes.map((node) => {
    const newId = `node-${randomUUID().slice(0, 8)}`;
    idMap.set(node.id, newId);
    const clonedData = structuredClone(node.data);
    if (!isWorkflowSource(template, node)) clonedData.status = 'idle';
    for (const key of ['imageMask', 'videoUpscaleUrl', 'referenceLinks']) delete clonedData[key];
    delete clonedData.lastJobId;
    delete clonedData.errorMessage;
    // A/B comparisons need distinct video families even when only one alternative exists.
    const compare = template.id === 'tpl-ab-compare-h3-happywan' && node.type === 'video';
    routing?.bind(node.type, clonedData, !compare, !compare);
    return {
      ...structuredClone(node),
      id: newId,
      data: clonedData,
    };
  });

  const edges: CanvasEdge[] = template.edges
    .filter((e) => idMap.has(e.source) && idMap.has(e.target))
    .map((edge) => ({
      ...structuredClone(edge),
      id: `edge-${randomUUID().slice(0, 8)}`,
      source: idMap.get(edge.source)!,
      target: idMap.get(edge.target)!,
      animated: false,
    }));

  const { nodes: laidOutNodes } = ensureNonOverlappingLayout(nodes, edges);
  return { nodes: laidOutNodes, edges, ...routing?.report(laidOutNodes, { nodes: laidOutNodes, edges }, { aspectRatio }) };
}

export interface ListTemplatesOptions {
  locale?: string;
  refresh?: boolean;
}

export class TemplateStore {
  readonly templatesPath: string;
  readonly prismCatalog: PrismTemplateCatalog;
  readonly interactivePrismCatalog: PrismTemplateCatalog | null;
  private readonly syncErrorContext = new AsyncLocalStorage<{ syncError: string | null }>();

  constructor(templatesPath?: string, prismCatalog?: PrismTemplateCatalog | PrismTemplateCatalogOptions, interactivePrismCatalog?: PrismTemplateCatalog | PrismTemplateCatalogOptions) {
    this.templatesPath = path.resolve(templatesPath ?? getTemplatesFilePath());
    this.prismCatalog = prismCatalog instanceof PrismTemplateCatalog ? prismCatalog : new PrismTemplateCatalog(prismCatalog);
    this.interactivePrismCatalog = createInteractivePrismCatalog(this.prismCatalog, interactivePrismCatalog);
  }

  private async readCustomTemplates(): Promise<WorkflowTemplate[]> {
    if (!existsSync(this.templatesPath)) {
      return [];
    }
    try {
      const raw = await readFile(this.templatesPath, 'utf8');
      const parsed = JSON.parse(raw) as WorkflowTemplate[];
      return Array.isArray(parsed)
        ? parsed.map((t) => ({ ...t, builtin: false, source: 'custom' as const }))
        : [];
    } catch {
      return [];
    }
  }

  private async writeCustomTemplates(list: WorkflowTemplate[]): Promise<void> {
    await mkdir(path.dirname(this.templatesPath), { recursive: true });
    await writeJsonAtomic(this.templatesPath, list);
  }

  private static builtinTemplates(): WorkflowTemplate[] {
    return BUILTIN_WORKFLOW_TEMPLATES.map((t) => ({
      ...t,
      source: 'builtin' as const,
      nodeCount: t.nodeCount ?? t.nodes.length,
      canvasCount: t.canvasCount ?? 1,
    }));
  }

  private readRepositoryTemplates(refresh?: boolean): Promise<WorkflowTemplate[]> {
    // fail-open: unreadable repository templates fall back to built-in/empty catalog
    return this.prismCatalog.getRepositoryTemplates(Boolean(refresh)).catch(() => []);
  }

  async captureListTemplatesSync(
    fn: () => Promise<WorkflowTemplate[]>,
  ): Promise<{ templates: WorkflowTemplate[]; syncError: string | null }> {
    const box = { syncError: null as string | null };
    const templates = await this.syncErrorContext.run(box, fn);
    return { templates, syncError: box.syncError };
  }

  async listTemplates(
    category?: WorkflowTemplate['category'],
    opts: ListTemplatesOptions = {},
  ): Promise<WorkflowTemplate[]> {
    const locale = opts.locale ?? 'en-US';
    const [custom, prismResult] = await Promise.all([
      this.readCustomTemplates(),
      this.prismCatalog
        .listPrismTemplatesWithStatus(locale, Boolean(opts.refresh))
        .catch((err) => ({
          templates: [] as WorkflowTemplate[],
          syncError: err instanceof Error ? err.message : String(err),
        })),
    ]);
    const ctx = this.syncErrorContext.getStore();
    if (ctx) {
      ctx.syncError = prismResult.syncError;
    }
    const prism = prismResult.templates.filter((t) => !isInteractiveWorkflowTemplate(t));

    // Merge priority: user custom > Prism CMS published.
    // Repository & inline built-in starters act strictly as offline fallbacks when Prism returns none,
    // so legacy starter cards are not mixed into the published Prism catalog.
    const merged: WorkflowTemplate[] = [];
    const seen = new Set<string>();
    const add = (list: WorkflowTemplate[], shouldLocalize: boolean) => {
      for (const item of list) {
        if (!item?.id || seen.has(item.id) || isInteractiveWorkflowTemplate(item)) continue;
        seen.add(item.id);
        merged.push(shouldLocalize ? localizeWorkflowTemplate(item, locale) : item);
      }
    };

    add(custom, false);
    add(prism, false);
    if (prism.length === 0) {
      const repository = await this.readRepositoryTemplates(opts.refresh);
      add(repository, true);
      add(TemplateStore.builtinTemplates(), true);
    }

    return category ? merged.filter((t) => t.category === category) : merged;
  }

  listInteractiveTemplates(opts: ListTemplatesOptions = {}): Promise<WorkflowTemplate[]> {
    return listInteractiveWorkflowTemplates(this.interactivePrismCatalog, this.prismCatalog, opts);
  }

  listInteractiveTemplatesWithStatus(opts: ListTemplatesOptions = {}): Promise<{ templates: WorkflowTemplate[]; syncError: string | null }> {
    return listInteractiveWorkflowTemplatesWithStatus(this.interactivePrismCatalog, this.prismCatalog, opts);
  }

  async getInteractiveTemplate(id: string, opts: ListTemplatesOptions = {}): Promise<WorkflowTemplate | undefined> {
    return (await this.listInteractiveTemplates(opts)).find((t) => t.id === id);
  }

  async getTemplate(id: string, opts: ListTemplatesOptions = {}): Promise<WorkflowTemplate | undefined> {
    const direct = (await this.listTemplates(undefined, opts)).find((t) => t.id === id);
    if (direct) return direct;
    // Keep legacy repository/built-in starters resolvable by explicit ID (e.g. DSH deep links
    // and existing project/template references) even when omitted from online catalog listings.
    const locale = opts.locale ?? 'en-US';
    const repoMatch = (await this.readRepositoryTemplates(opts.refresh)).find((t) => t.id === id && !isInteractiveWorkflowTemplate(t));
    if (repoMatch) return localizeWorkflowTemplate(repoMatch, locale);
    const builtinMatch = TemplateStore.builtinTemplates().find((t) => t.id === id);
    return builtinMatch ? localizeWorkflowTemplate(builtinMatch, locale) : undefined;
  }

  async getCatalogStatus(): Promise<PrismTemplateCatalogStatus> {
    return this.prismCatalog.getStatus();
  }

  async refreshCatalog(): Promise<PrismTemplateCatalogStatus> {
    await Promise.all([
      this.prismCatalog.sync(true),
      this.prismCatalog.getRepositoryTemplates(true),
    ]);
    return this.prismCatalog.getStatus();
  }

  async saveTemplate(input: {
    id?: string;
    name: string;
    description?: string;
    category?: WorkflowTemplate['category'];
    aspectRatio?: AspectRatio;
    tags?: string[];
    nodes: CanvasNode[];
    edges: CanvasEdge[];
  }): Promise<WorkflowTemplate> {
    if (!input.name?.trim()) {
      throw new Error('Template name is required');
    }
    const existing = await this.readCustomTemplates();
    const sanitizedNodes: CanvasNode[] = storedNodes(input.nodes ?? []).map((node) => {
      const cloned = structuredClone(node);
      for (const key of ['imageMask', 'videoUpscaleUrl', 'referenceLinks']) delete cloned.data[key];
      cloned.data.status = 'idle';
      cloned.data.stale = false;
      cloned.data.staleReason = undefined;
      cloned.data.staleSince = undefined;
      return cloned;
    });
    const aspectRatio = input.aspectRatio ?? '9:16';
    const rawTags = input.tags?.length ? input.tags : ['custom'];
    const dedupedTags = [...new Set(rawTags.filter((tag) => tag && tag !== aspectRatio))];
    const template: WorkflowTemplate = {
      id: input.id?.trim() || `tpl-${randomUUID().slice(0, 8)}`,
      name: input.name.trim(),
      description:
        input.description?.trim() ||
        `Custom workflow template (${sanitizedNodes.length} nodes)`,
      category: input.category ?? 'custom',
      aspectRatio,
      tags: dedupedTags.length > 0 ? dedupedTags : ['custom'],
      builtin: false,
      nodes: sanitizedNodes,
      edges: structuredClone(input.edges ?? []),
      createdAt: new Date().toISOString(),
    };

    const next = [template, ...existing.filter((t) => t.id !== template.id)];
    await this.writeCustomTemplates(next);
    return template;
  }

  async deleteTemplate(id: string): Promise<boolean> {
    if (BUILTIN_WORKFLOW_TEMPLATES.some((t) => t.id === id)) {
      throw new Error('Cannot delete built-in workflow template');
    }
    const existing = await this.readCustomTemplates();
    const filtered = existing.filter((t) => t.id !== id);
    if (filtered.length === existing.length) {
      const repoTemplates = await this.prismCatalog.getRepositoryTemplates().catch(() => []);
      if (repoTemplates.some((t) => t.id === id)) {
        throw new Error('Cannot delete built-in workflow template');
      }
      return false;
    }
    await this.writeCustomTemplates(filtered);
    return true;
  }

  async instantiateProject(
    projectStore: ProjectStore,
    templateId: string,
    opts: { name?: string; locale?: string; providers?: ProviderService; signal?: AbortSignal; onPersist?: () => void } = {},
  ): Promise<{
    project: ProjectMetadata;
    canvas: CanvasDocument;
    template: WorkflowTemplate;
    blockedNodes?: BlockedNode[];
  }> {
    const template = await this.getTemplate(templateId, { locale: opts.locale });
    if (!template) {
      throw new Error(`Template not found: ${templateId}`);
    }

    opts.signal?.throwIfAborted();
    if (template.bundleSha256) {
      const zipBytes = await this.prismCatalog.downloadVerifiedBundle(template, opts.signal);
      opts.signal?.throwIfAborted();
      opts.onPersist?.();
      let { project, canvas } = await importProjectZip(projectStore, zipBytes, {
        fromTemplate: true, name: opts.name?.trim() || template.name,
      });
      if (opts.providers) {
        const routing = await loadGraphModels(opts.providers, [], { allowFallbackOnly: true });
        if (routing) {
          for (const ref of project.canvases) {
            const doc = ref.id === canvas.id ? canvas : await projectStore.getCanvas(project.id, ref.id);
            if (routing.bindTemplate(doc)) {
              const saved = await projectStore.updateCanvas(project.id, ref.id, { nodes: doc.nodes });
              if (ref.id === canvas.id) canvas = saved;
            }
          }
        }
      }
      return { project: await projectStore.updateProject(project.id, { sourceTemplateId: template.id }), canvas, template };
    }

    const { nodes, edges, ...report } = await cloneAndRemapTemplateGraph(template, opts.providers);
    opts.signal?.throwIfAborted();
    opts.onPersist?.();
    const kind: ProjectMetadata['kind'] =
      template.kind ??
      (template.category === 'comic-drama'
        ? 'comic-drama'
        : template.category === 'short-drama'
          ? 'short-drama'
          : 'video');

    const { project, canvas } = await projectStore.createProject({
      name: opts.name?.trim() || template.name,
      description: template.description,
      kind,
      aspectRatio: template.aspectRatio,
      tags: template.tags,
      initialCanvasName: 'Canvas 1',
      initialNodes: nodes,
      initialEdges: edges,
    });
    return {
      project: await projectStore.updateProject(project.id, { sourceTemplateId: template.id }),
      canvas,
      template,
      ...report,
    };
  }

  async instantiateCanvas(
    projectStore: ProjectStore,
    projectId: string,
    templateId: string,
    opts: { agentSource?: { canvasId: string; revision: string }; name?: string; locale?: string; providers?: ProviderService; signal?: AbortSignal; onPersist?: () => void } = {},
  ): Promise<{ canvas: CanvasDocument; template: WorkflowTemplate; blockedNodes?: BlockedNode[] }> {
    const template = await this.getTemplate(templateId, { locale: opts.locale });
    if (!template) {
      throw new Error(`Template not found: ${templateId}`);
    }
    opts.signal?.throwIfAborted();
    if (template.bundleSha256) {
      const zipBytes = await this.prismCatalog.downloadVerifiedBundle(template, opts.signal);
      opts.signal?.throwIfAborted();
      opts.onPersist?.();
      let canvas = await importCanvasFromZip(projectStore, projectId, zipBytes, {
        name: opts.name?.trim() || template.name,
        agentSource: opts.agentSource,
      });
      if (opts.providers) {
        const routing = await loadGraphModels(opts.providers, [], { allowFallbackOnly: true });
        if (routing?.bindTemplate(canvas)) {
          canvas = await projectStore.updateCanvas(projectId, canvas.id, { nodes: canvas.nodes });
        }
      }
      return { canvas, template };
    }
    const { nodes, edges, ...report } = await cloneAndRemapTemplateGraph(template, opts.providers, (await projectStore.getProject(projectId)).aspectRatio);
    opts.signal?.throwIfAborted();
    opts.onPersist?.();
    const canvas = await projectStore.createCanvas(projectId, {
      name: opts.name?.trim() || template.name,
      nodes,
      edges,
      agentSource: opts.agentSource,
    });
    return { canvas, template, ...report };
  }
}

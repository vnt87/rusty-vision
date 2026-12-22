import { BRAND } from '../../shared/brand.ts';
import { createHash, randomUUID } from 'node:crypto';
import path from 'node:path';
import { resolveModelAlias } from '../../shared/model-presets.ts';
import type {
  CanvasDocument,
  CanvasNode,
  ProjectMetadata,
  StoryEntity,
} from '../../shared/types.ts';
import { MissingProviderCredentialsError } from '../providers/errors.ts';
import { LinkError } from '../providers/link.ts';
import { emitEvent } from '../events.ts';
import type { ProviderGatewayLike } from '../workflows/executor.ts';
import { CanvasRevisionConflictError, type ProjectStore, readJsonFile, writeJsonAtomic } from './store.ts';

const CAST_VOICES = ['Zephyr', 'Puck', 'Kore', 'Fenrir'] as const;

export interface ExtractEntitiesOptions {
  signal?: AbortSignal;
  onPersist?: () => void;
  text?: string;
  canvasId?: string;
  expectedRevision?: string;
  conversationKey?: string;
  createCharacterNodes?: boolean;
  createMaterialPresets?: boolean;
  model?: string;
}

export interface ExtractEntitiesResult {
  entities: StoryEntity[];
  project: ProjectMetadata;
  canvas?: CanvasDocument;
  createdNodes: CanvasNode[];
}

function extractJsonArrayOrObject(raw: string): unknown {
  const trimmed = raw.trim();
  const fenced = trimmed.match(/```(?:json)?\s*([\s\S]*?)```/i);
  const candidate = fenced ? fenced[1].trim() : trimmed;
  try {
    return JSON.parse(candidate);
  } catch {
    const firstBrace = candidate.indexOf('{');
    const lastBrace = candidate.lastIndexOf('}');
    if (firstBrace !== -1 && lastBrace > firstBrace) {
      return JSON.parse(candidate.slice(firstBrace, lastBrace + 1));
    }
    const firstBracket = candidate.indexOf('[');
    const lastBracket = candidate.lastIndexOf(']');
    if (firstBracket !== -1 && lastBracket > firstBracket) {
      return JSON.parse(candidate.slice(firstBracket, lastBracket + 1));
    }
    throw new Error('Entity extraction LLM output did not contain valid JSON');
  }
}

function deterministicFallbackEntities(text: string): StoryEntity[] {
  const entities: StoryEntity[] = [];
  const lower = text.toLowerCase();

  // Heuristic match for names introduced by a role, in Vietnamese or English scripts
  const matches = new Set<string>();
  const named = text.matchAll(/(?:thám tử|kiếm khách|cô gái|chàng trai|detective|hacker)\s+(\p{Lu}\p{Ll}+(?:\s+\p{Lu}\p{Ll}+){0,2})/gu);
  for (const m of named) {
    matches.add(m[1]);
  }

  let voiceIdx = 0;
  for (const name of matches) {
    if (entities.length >= 4) break;
    const voiceId = CAST_VOICES[voiceIdx % CAST_VOICES.length];
    voiceIdx += 1;
    entities.push({
      id: `ent-${randomUUID().slice(0, 6)}`,
      name,
      kind: 'character',
      description: `Core script character “${name}”`,
      visualPrompt: `Consistent East Asian character ${name}, detailed facial features, distinctive wardrobe matching the story setting`,
      voiceId,
    });
  }

  if (entities.length === 0) {
    entities.push({
      id: `ent-${randomUUID().slice(0, 6)}`,
      name: 'Lead',
      kind: 'character',
      description: 'Lead character (extracted automatically)',
      visualPrompt:
        'Consistent East Asian lead character, expressive eyes, cinematic tailored costume, clean reference portrait',
      voiceId: CAST_VOICES[0],
    });
  }

  entities.push({
    id: `ent-${randomUUID().slice(0, 6)}`,
    name: lower.includes('cyber') ? 'Neon street' : 'Main scene',
    kind: 'scene',
    description: 'Core main scene',
    visualPrompt:
      'Atmospheric cinematic main scene backdrop, consistent architectural lighting and wet ground reflections',
  });

  return entities;
}

function normalizeEntities(raw: unknown): StoryEntity[] {
  const arr = Array.isArray(raw)
    ? raw
    : raw && typeof raw === 'object' && Array.isArray((raw as Record<string, unknown>).entities)
      ? ((raw as Record<string, unknown>).entities as Array<Record<string, unknown>>)
      : [];

  let voiceCounter = 0;
  const out: StoryEntity[] = [];
  const seenNames = new Set<string>();

  for (const item of arr) {
    if (!item || typeof item !== 'object') continue;
    const rec = item as Record<string, unknown>;
    const name = String(rec.name ?? '').trim();
    if (!name || seenNames.has(name.toLowerCase())) continue;
    seenNames.add(name.toLowerCase());

    const rawKind = String(rec.kind ?? 'character').toLowerCase();
    const kind: StoryEntity['kind'] =
      rawKind === 'scene' || rawKind === 'location'
        ? 'scene'
        : rawKind === 'prop' || rawKind === 'item'
          ? 'prop'
          : 'character';

    const voiceId =
      kind === 'character'
        ? String(
            rec.voiceId && CAST_VOICES.includes(rec.voiceId as (typeof CAST_VOICES)[number])
              ? rec.voiceId
              : CAST_VOICES[voiceCounter++ % CAST_VOICES.length],
          )
        : undefined;

    out.push({
      id: String(rec.id || `ent-${randomUUID().slice(0, 6)}`),
      name,
      kind,
      description: String(rec.description || `${name}`),
      visualPrompt: String(
        rec.visualPrompt || rec.visual_prompt || rec.description || name,
      ),
      ...(voiceId ? { voiceId } : {}),
    });
  }

  return out;
}

export async function extractProjectEntities(
  store: ProjectStore,
  providers: ProviderGatewayLike,
  projectId: string,
  opts: ExtractEntitiesOptions = {},
): Promise<ExtractEntitiesResult> {
  const project = await store.getProject(projectId);
  const hasLibrary = !!store.userDataRoot;
  if (opts.createMaterialPresets && !hasLibrary) throw new Error('Material library not found');
  const targetCanvasId = opts.canvasId ?? project.activeCanvasId;
  let canvas = await store.getCanvas(project.id, targetCanvasId).catch(() => undefined);

  if (opts.expectedRevision && canvas?.revision !== opts.expectedRevision) {
    throw new CanvasRevisionConflictError(opts.expectedRevision, canvas?.revision ?? '');
  }
  const checkRevision = async () => {
    if (!opts.expectedRevision) return;
    const fresh = await store.getCanvas(project.id, targetCanvasId);
    if (fresh.revision !== opts.expectedRevision) {
      throw new CanvasRevisionConflictError(opts.expectedRevision, fresh.revision ?? '');
    }
  };
  let sourceText = (opts.text ?? '').trim();
  if (!sourceText && canvas) {
    const parts: string[] = [];
    for (const node of canvas.nodes) {
      if (node.type === 'text' || node.type === 'script' || node.type === 'director') {
        const snippet = (node.data.outputText || node.data.prompt || '').trim();
        if (snippet) parts.push(snippet);
        if (node.data.scriptShots?.length) {
          parts.push(
            node.data.scriptShots
              .map((s) => `${s.title}: ${s.scene} (${s.dialogue ?? ''})`)
              .join('\n'),
          );
        }
      }
    }
    sourceText = parts.join('\n\n').trim();
  }

  if (!sourceText) {
    sourceText = project.description || project.name;
  }

  // A project-only retry can reuse the saved links. Keep just the last digest
  // outside the project bundle, and invalidate it when the input or saved state changes.
  const receipt = !hasLibrary && opts.createCharacterNodes && canvas
    ? path.join(project.rootDir, '.opentv', 'entity-extraction.json') : undefined;
  const fingerprint = (entities: StoryEntity[]) => createHash('sha256').update(JSON.stringify([
    sourceText, opts.model, opts.conversationKey, canvas?.revision, entities,
  ])).digest('hex');
  if (receipt && project.entities?.length) {
    const last = await readJsonFile<string>(receipt).catch(() => undefined);
    opts.signal?.throwIfAborted();
    if (last === fingerprint(project.entities)) {
      return { entities: project.entities, project, canvas, createdNodes: [] };
    }
  }

  let extracted: StoryEntity[] = [];
  let modelSucceeded = false;
  try {
    const model = opts.model ? resolveModelAlias(opts.model) : undefined;
    opts.signal?.throwIfAborted();
    const llmRes = await providers.generateText({
      beforeDispatch: checkRevision,
      signal: opts.signal,
      model,
      conversationKey: opts.conversationKey,
      prompt: `Extract every core character, key scene and important prop from the script or idea below. For each character write an English visual prompt (visualPrompt) that keeps it consistent across shots and assign a voice (voiceId only from Zephyr, Puck, Kore, Fenrir, varied between characters):

${sourceText}

Return strictly this JSON, with name and description in the script's language: {"entities":[{"name":"Lam","kind":"character","description":"detective in a black coat, small scar over the right brow","visualPrompt":"East Asian male detective late 20s, dark trench coat, subtle scar above right eyebrow, damp black hair","voiceId":"Fenrir"}]}`,
      systemPrompt:
        `You are the ${BRAND.displayName} production art director. Output only a valid JSON object, with precise character visualPrompts usable directly for turnaround sheets and storyboards.`,
      responseFormatJson: true,
    });
    extracted = normalizeEntities(extractJsonArrayOrObject(llmRes.text));
    modelSucceeded = extracted.length > 0;
  } catch (error) {
    opts.signal?.throwIfAborted();
    if (error instanceof LinkError || error instanceof MissingProviderCredentialsError || error instanceof CanvasRevisionConflictError) throw error;
    extracted = deterministicFallbackEntities(sourceText);
  }

  opts.signal?.throwIfAborted();
  opts.onPersist?.();
  if (extracted.length === 0) {
    opts.signal?.throwIfAborted();
    extracted = deterministicFallbackEntities(sourceText);
  }

  await checkRevision();
  // Merge with existing entities by name (preserving existing refAssetPath / refNodeId if present)
  const merged = [...(project.entities ?? [])];
  for (const ent of extracted) {
    const idx = merged.findIndex(
      (e) => e.name.toLowerCase() === ent.name.toLowerCase() && e.kind === ent.kind,
    );
    if (idx >= 0) {
      merged[idx] = {
        ...merged[idx],
        ...ent,
        id: merged[idx].id,
        refAssetPath: merged[idx].refAssetPath,
        refNodeId: merged[idx].refNodeId,
      };
    } else {
      merged.push(ent);
    }
  }

  const createdNodes: CanvasNode[] = [];
  if (opts.createCharacterNodes && canvas) {
    const characters = merged.filter((e) => e.kind === 'character');
    const charImgBinding = await providers
      .resolveNodeModelBinding?.({ nodeType: 'image', mode: 'text-to-image', aspectRatio: '16:9' })
      .catch(() => undefined);
    const newNodes: CanvasNode[] = [];
    for (let i = 0; i < characters.length; i++) {
      const char = characters[i];
      if (char.refNodeId && canvas.nodes.some((n) => n.id === char.refNodeId)) {
        continue;
      }
      const nodeId = `char-${randomUUID().slice(0, 6)}`;
      const node: CanvasNode = {
        id: nodeId,
        type: 'image',
        position: {
          x: 100 + i * 320,
          y: -220,
        },
        data: {
          label: `Character turnaround · ${char.name}`,
          nodeType: 'image',
          status: 'idle',
          mode: 'text-to-image',
          ...(charImgBinding?.model ? { model: charImgBinding.model } : {}),
          ...(charImgBinding?.providerId ? { providerId: charImgBinding.providerId } : {}),
          aspectRatio: '16:9',
          ...(charImgBinding?.reconciledParams ?? {}),
          prompt: `Character turnaround reference sheet (front view, side profile, back view) on clean neutral studio background, ${char.visualPrompt}, ultra detailed, consistent design`,
        },
      };
      char.refNodeId = nodeId;
      newNodes.push(node);
      createdNodes.push(node);
    }

    if (newNodes.length > 0) {
      opts.signal?.throwIfAborted();
      canvas = await store.updateCanvas(project.id, canvas.id, {
        nodes: [...canvas.nodes, ...newNodes],
      }, { expectedRevision: opts.expectedRevision });
      emitEvent({
        type: 'canvas:updated',
        projectId: project.id,
        canvasId: canvas.id,
        payload: { canvas },
      });
    }
  }

  if (hasLibrary && opts.createMaterialPresets !== false) {
    const existingMaterials = await store.listMaterials('character');
    for (const ent of merged.filter((e) => e.kind === 'character')) {
      const exists = existingMaterials.some(
        (m) => m.name.toLowerCase() === ent.name.toLowerCase(),
      );
      if (!exists) {
        opts.signal?.throwIfAborted();
        await store.createUserMaterial({
          category: 'character',
          name: ent.name,
          nameEn: ent.name,
          description: ent.description,
          promptSnippet: ent.visualPrompt,
          tags: ['character-extraction', ent.voiceId ?? 'Zephyr'],
          aspectHint: project.aspectRatio,
          characterSheet: {
            appearance: ent.description,
            wardrobe: ent.visualPrompt,
            voiceStyle: ent.voiceId,
          },
        });
      }
    }
  }

  opts.signal?.throwIfAborted();
  const updatedProject = await store.updateProject(project.id, {
    entities: merged,
  });
  if (receipt && modelSucceeded) {
    // A missing retry receipt must never turn a committed extraction into an error.
    await writeJsonAtomic(receipt, fingerprint(merged)).catch(() => undefined);
  }
  emitEvent({
    type: 'project:updated',
    projectId: updatedProject.id,
    payload: { project: updatedProject },
  });

  return {
    entities: merged,
    project: updatedProject,
    canvas,
    createdNodes,
  };
}

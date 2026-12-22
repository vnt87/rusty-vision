import type { CanvasEdge, CanvasNode, NodeType } from './types.ts';
import { inferModeFromModelId } from './model-capabilities.ts';
import {
  NODE_CONNECTION_WHITELIST,
  getNodeInputPorts,
  getNodeOutputPorts,
  type PortChannel,
  type PortSpec,
} from './canvas-port-specs.ts';

export {
  NODE_CONNECTION_WHITELIST,
  getNodeInputPorts,
  getNodeOutputPorts,
  type PortChannel,
  type PortSpec,
} from './canvas-port-specs.ts';
export {
  getQuickSpawnOptions,
  getUniversalQuickSpawnCatalog,
  type QuickSpawnOption,
  type UniversalQuickSpawnItem,
} from './canvas-quick-spawn.ts';

export function defaultTargetHandleForChannel(channel: PortChannel): string {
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

export function canNodesConnect(
  sourceType: NodeType,
  targetType: NodeType,
  _targetMode?: string,
): boolean {
  return NODE_CONNECTION_WHITELIST[sourceType].includes(targetType);
}

export function canvasPortMode(node: Pick<CanvasNode, 'type' | 'data'>) {
  const { mode, model } = node.data;
  if (node.type === 'video' && (inferModeFromModelId('video', model) === 'lipsync' ||
    (!mode?.trim() && model?.trim().toLowerCase() === 'sync-3') ||
    ['lipsync', 'lip-sync', 'lip_sync'].includes(mode?.trim().toLowerCase() ?? ''))) return 'lipsync';
  return mode;
}

export interface ConnectionCheckResult {
  valid: boolean;
  reasonVi?: string;
  reasonEn?: string;
  channel?: PortChannel;
  resolvedSourceHandle?: string;
  resolvedTargetHandle?: string;
  labelVi?: string;
  labelEn?: string;
}

const CHANNEL_LABEL_VI: Record<PortChannel, string> = {
  text: 'văn bản',
  image: 'hình ảnh',
  video: 'video',
  audio: 'âm thanh',
};

const CHANNEL_LABEL_EN: Record<PortChannel, string> = {
  text: 'Text',
  image: 'Image',
  video: 'Video',
  audio: 'Audio',
};

const FALLBACK_HANDLE_LABELS: Record<string, { labelVi: string; labelEn: string }> = {
  prompt: { labelVi: 'Câu lệnh', labelEn: 'Prompt' },
  first_frame: { labelVi: 'Khung đầu', labelEn: 'First Frame' },
  last_frame: { labelVi: 'Khung cuối', labelEn: 'Last Frame' },
  ref_image: { labelVi: 'Ảnh tham chiếu', labelEn: 'Reference Image' },
  video: { labelVi: 'Rãnh video', labelEn: 'Video' },
  audio: { labelVi: 'Rãnh âm thanh', labelEn: 'Audio' },
};

export function canConnectPorts(
  sourceType: NodeType,
  sourceHandle: string | null | undefined,
  targetType: NodeType,
  targetHandle: string | null | undefined,
  targetMode?: string,
): ConnectionCheckResult {
  const sourcePorts = getNodeOutputPorts(sourceType);
  const trimmedSource = sourceHandle?.trim();
  const srcPort =
    !trimmedSource || trimmedSource === 'out'
      ? sourcePorts[0]
      : sourcePorts.find((p) => p.id === trimmedSource) ?? sourcePorts[0];

  if (!srcPort) {
    return {
      valid: false,
      reasonVi: 'Nút nguồn không có cổng đầu ra khả dụng',
      reasonEn: 'Source node has no available output port',
    };
  }

  const targetPorts = getNodeInputPorts(targetType, targetMode);
  const trimmedTarget = targetHandle?.trim();

  let tgtPort: PortSpec | undefined;
  if (!trimmedTarget || trimmedTarget === 'in') {
    tgtPort = targetPorts.find((p) => p.channel === srcPort.channel);
    if (!tgtPort) {
      return {
        valid: false,
        reasonVi: `Không thể nối: nút đích không nhận đầu vào ${CHANNEL_LABEL_VI[srcPort.channel]}`,
        reasonEn: `Incompatible: target node does not accept ${CHANNEL_LABEL_EN[srcPort.channel].toLowerCase()} input`,
      };
    }
  } else {
    tgtPort = targetPorts.find((p) => p.id === trimmedTarget);
    if (!tgtPort) {
      return {
        valid: false,
        reasonVi: `Không thể nối: chế độ hiện tại của nút đích không có cổng “${trimmedTarget}”`,
        reasonEn: `Incompatible: target port "${trimmedTarget}" does not exist in current mode`,
      };
    }
  }

  if (srcPort.channel !== tgtPort.channel) {
    return {
      valid: false,
      reasonVi: `Kênh không khớp: đầu ra ${CHANNEL_LABEL_VI[srcPort.channel]} không nối được vào cổng “${tgtPort.labelVi}” (${CHANNEL_LABEL_VI[tgtPort.channel]})`,
      reasonEn: `Channel mismatch: ${CHANNEL_LABEL_EN[srcPort.channel]} output cannot connect to "${tgtPort.labelEn}" (${CHANNEL_LABEL_EN[tgtPort.channel]}) port`,
    };
  }

  return {
    valid: true,
    channel: srcPort.channel,
    resolvedSourceHandle: srcPort.id,
    resolvedTargetHandle: tgtPort.id,
    labelVi: tgtPort.labelVi,
    labelEn: tgtPort.labelEn,
  };
}

export function getEdgeSemanticBadge(
  edge: CanvasEdge,
  nodesById: Map<string, CanvasNode>,
  isVi: boolean,
): { label?: string; channel: PortChannel } {
  const sourceNode = nodesById.get(edge.source);
  const targetNode = nodesById.get(edge.target);

  if (sourceNode && targetNode) {
    const check = canConnectPorts(
      sourceNode.type,
      edge.sourceHandle,
      targetNode.type,
      edge.targetHandle,
      canvasPortMode(targetNode),
    );
    if (check.valid && check.channel) {
      return {
        label: isVi ? check.labelVi : check.labelEn,
        channel: check.channel,
      };
    }

    const fallbackChannel = getNodeOutputPorts(sourceNode.type)[0]?.channel ?? 'text';
    const trimmedTarget = edge.targetHandle?.trim();
    const fallbackHandleMeta = trimmedTarget ? FALLBACK_HANDLE_LABELS[trimmedTarget] : undefined;
    return {
      label: fallbackHandleMeta
        ? isVi
          ? fallbackHandleMeta.labelVi
          : fallbackHandleMeta.labelEn
        : edge.label,
      channel: fallbackChannel,
    };
  }

  if (sourceNode) {
    const channel = getNodeOutputPorts(sourceNode.type)[0]?.channel ?? 'text';
    return { label: edge.label, channel };
  }

  return { label: edge.label, channel: 'text' };
}

export interface ReconcileModeEdgesResult {
  edges: CanvasEdge[];
  remappedCount: number;
  removedCount: number;
}

export function reconcileEdgesForNodeMode(
  targetNode: CanvasNode,
  edges: CanvasEdge[],
  nodesById: Map<string, CanvasNode>,
): ReconcileModeEdgesResult {
  const mode = canvasPortMode(targetNode);
  const inputPorts = getNodeInputPorts(targetNode.type, mode);
  const preserveSources = targetNode.type === 'video' && mode === 'lipsync';
  const inputPortById = new Map(inputPorts.map((p) => [p.id, p]));
  const occupiedSingleSlots = new Set<string>();
  let remappedCount = 0;
  let removedCount = 0;
  const nextEdges: CanvasEdge[] = [];

  for (const edge of edges) {
    if (edge.target !== targetNode.id) {
      nextEdges.push(edge);
      continue;
    }

    const srcNode = nodesById.get(edge.source);
    if (!srcNode) {
      nextEdges.push(edge);
      continue;
    }

    const srcPorts = getNodeOutputPorts(srcNode.type);
    const srcPort =
      (edge.sourceHandle && edge.sourceHandle !== 'out'
        ? srcPorts.find((p) => p.id === edge.sourceHandle)
        : undefined) ?? srcPorts[0];
    if (!srcPort) {
      removedCount += 1;
      continue;
    }

    // Keep inactive references intact. They cannot become a source clip or dubbing track.
    if (targetNode.type === 'video' && (edge.targetHandle === 'ref_video' || edge.targetHandle === 'ref_audio')) {
      nextEdges.push(edge);
      continue;
    }
    const existingPort = edge.targetHandle ? inputPortById.get(edge.targetHandle) : undefined;
    if (existingPort && existingPort.channel === srcPort.channel) {
      if (!existingPort.multiple && !preserveSources) {
        if (occupiedSingleSlots.has(existingPort.id)) {
          removedCount += 1;
          continue;
        }
        occupiedSingleSlots.add(existingPort.id);
      }
      nextEdges.push(edge);
      continue;
    }

    const candidate =
      inputPorts.find(
        (p) => p.channel === srcPort.channel && (preserveSources || p.multiple || !occupiedSingleSlots.has(p.id)),
      ) ?? null;

    if (!candidate) {
      removedCount += 1;
      continue;
    }

    if (!candidate.multiple) {
      occupiedSingleSlots.add(candidate.id);
    }
    remappedCount += 1;
    nextEdges.push({
      ...edge,
      sourceHandle: srcPort.id,
      targetHandle: candidate.id,
    });
  }

  // When switching a video node into image-to-video, an incoming edge that previously
  // targeted `ref_image` (e.g. from reference-to-video) would otherwise keep `ref_image`
  // while leaving `first_frame` empty and failing first-frame validation.
  if (
    targetNode.type === 'video' &&
    mode === 'image-to-video' &&
    !occupiedSingleSlots.has('first_frame') &&
    !targetNode.data.inputAssets?.some(
      (a) => a.kind === 'image' && a.role === 'first_frame',
    )
  ) {
    const promoteIdx = nextEdges.findIndex(
      (e) => e.target === targetNode.id && e.targetHandle === 'ref_image',
    );
    if (promoteIdx >= 0) {
      nextEdges[promoteIdx] = {
        ...nextEdges[promoteIdx],
        targetHandle: 'first_frame',
      };
      remappedCount += 1;
    }
  }

  return {
    edges: remappedCount > 0 || removedCount > 0 ? nextEdges : edges,
    remappedCount,
    removedCount,
  };
}

export type ConnectionPlanResult =
  | { status: 'invalid'; check: ConnectionCheckResult }
  | {
      status: 'duplicate';
      resolvedSourceHandle: string | null;
      resolvedTargetHandle: string | null;
    }
  | {
      status: 'connect';
      resolvedSourceHandle: string | null;
      resolvedTargetHandle: string | null;
      replaceEdgeIds: string[];
    };

function resolveEffectiveOutputPort(
  sourceType: NodeType,
  sourceHandle: string | null | undefined,
): PortSpec | undefined {
  const sourcePorts = getNodeOutputPorts(sourceType);
  const trimmed = sourceHandle?.trim();
  if (!trimmed || trimmed === 'out') return sourcePorts[0];
  return sourcePorts.find((p) => p.id === trimmed) ?? sourcePorts[0];
}

function resolveEffectiveTargetPort(
  targetPorts: PortSpec[],
  sourceChannel: PortChannel | undefined,
  targetHandle: string | null | undefined,
): PortSpec | undefined {
  const trimmed = targetHandle?.trim();
  if (!trimmed || trimmed === 'in') {
    return sourceChannel ? targetPorts.find((p) => p.channel === sourceChannel) : undefined;
  }
  return targetPorts.find((p) => p.id === trimmed);
}

export function resolveConnectionPlan(
  edges: CanvasEdge[],
  srcNode: CanvasNode,
  tgtNode: CanvasNode,
  sourceHandle?: string | null,
  targetHandle?: string | null,
  nodesById?: Map<string, CanvasNode>,
): ConnectionPlanResult {
  const check = canConnectPorts(
    srcNode.type,
    sourceHandle,
    tgtNode.type,
    targetHandle,
    canvasPortMode(tgtNode),
  );
  if (!check.valid) {
    return { status: 'invalid', check };
  }

  const resolvedSourceHandle = check.resolvedSourceHandle ?? sourceHandle ?? null;
  let resolvedTargetHandle = check.resolvedTargetHandle ?? targetHandle ?? null;
  const tgtInputPorts = getNodeInputPorts(tgtNode.type, canvasPortMode(tgtNode));
  const hasExplicitTargetHandle = Boolean(targetHandle?.trim() && targetHandle.trim() !== 'in');

  const effectiveTargetHandleForEdge = (edge: CanvasEdge): string | null => {
    const raw = edge.targetHandle?.trim();
    if (raw && raw !== 'in') return raw;
    const edgeSrc = edge.source === srcNode.id ? srcNode : nodesById?.get(edge.source);
    const edgeSrcPort = edgeSrc ? resolveEffectiveOutputPort(edgeSrc.type, edge.sourceHandle) : undefined;
    return (
      resolveEffectiveTargetPort(tgtInputPorts, edgeSrcPort?.channel, edge.targetHandle)?.id ?? null
    );
  };

  if (!hasExplicitTargetHandle && resolvedTargetHandle && check.channel) {
    const alreadyConnectedSameChannel = edges.some((e) => {
      if (e.source !== srcNode.id || e.target !== tgtNode.id) return false;
      const existingSrcPort = resolveEffectiveOutputPort(srcNode.type, e.sourceHandle);
      if ((existingSrcPort?.id ?? null) !== resolvedSourceHandle) return false;
      const existingTgtPort = resolveEffectiveTargetPort(
        tgtInputPorts,
        existingSrcPort?.channel,
        e.targetHandle,
      );
      return existingTgtPort?.channel === check.channel;
    });
    if (alreadyConnectedSameChannel) {
      return { status: 'duplicate', resolvedSourceHandle, resolvedTargetHandle };
    }

    const initialPort = tgtInputPorts.find((p) => p.id === resolvedTargetHandle);
    const isInitialOccupied =
      initialPort &&
      !initialPort.multiple &&
      edges.some(
        (e) => e.target === tgtNode.id && effectiveTargetHandleForEdge(e) === resolvedTargetHandle,
      );
    if (isInitialOccupied) {
      const freeSameChannel = tgtInputPorts.find(
        (p) =>
          p.channel === check.channel &&
          p.id !== resolvedTargetHandle &&
          (p.multiple ||
            !edges.some((e) => e.target === tgtNode.id && effectiveTargetHandleForEdge(e) === p.id)),
      );
      if (freeSameChannel) {
        resolvedTargetHandle = freeSameChannel.id;
      }
    }
  }

  const exists = edges.some((e) => {
    if (e.source !== srcNode.id || e.target !== tgtNode.id) return false;
    const existingSrcId = resolveEffectiveOutputPort(srcNode.type, e.sourceHandle)?.id ?? null;
    const existingTgtId = effectiveTargetHandleForEdge(e);
    return existingSrcId === resolvedSourceHandle && existingTgtId === resolvedTargetHandle;
  });
  if (exists) {
    return { status: 'duplicate', resolvedSourceHandle, resolvedTargetHandle };
  }

  const tgtPort = resolvedTargetHandle
    ? tgtInputPorts.find((p) => p.id === resolvedTargetHandle)
    : undefined;
  const replaceEdgeIds =
    tgtPort && !tgtPort.multiple
      ? edges
          .filter(
            (e) => e.target === tgtNode.id && effectiveTargetHandleForEdge(e) === resolvedTargetHandle,
          )
          .map((e) => e.id)
      : [];

  return {
    status: 'connect',
    resolvedSourceHandle,
    resolvedTargetHandle,
    replaceEdgeIds,
  };
}

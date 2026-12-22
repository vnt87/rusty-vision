import type { ChargeSnapshot } from './charge.ts';
import type { CanvasDocument } from '../../shared/types.ts';

export type AgentMode = 'auto' | 'plan' | 'canvas-only';

export interface ToolConfirmRequest {
  toolName: string;
  charge?: { args: Record<string, unknown>; callId: string; explicit: boolean };
  /** One-line title shown to the user, for example "Generate 4 video clips" */
  title: string;
  /** Details, possibly including estimated cost; no keys or local absolute paths */
  detail: string;
}

export interface OpenTvToolContext {
  projectId: string;
  callId?: string;
  canvasId?: string;
  mode: AgentMode;
  signal?: AbortSignal;
  askBeforeExecution?: boolean;
  workflowIssue?(args: Record<string, unknown>): string | { retry: string } | undefined;
  blockMessage?(): string | undefined;
  takeCharge?(callId: string): ChargeSnapshot | undefined;
  authorized?(name: string, args: Record<string, unknown>): boolean;
  rememberDeletion?(before: CanvasDocument, nodeId: string): void;
  recordResult?(name: string, result: unknown): void;
  confirm(request: ToolConfirmRequest): Promise<boolean>;
}

export type OpenTvToolContent =
  | { type: 'text'; text: string }
  | { type: 'image'; data: string; mimeType: string };

export interface OpenTvToolResult {
  content: OpenTvToolContent[];
  isError?: boolean;
  /** The tool changed the canvas; the runtime emits canvas:updated for it */
  canvasChanged?: boolean;
}

export interface OpenTvAgentTool {
  name: string;
  description: string;
  /** JSON Schema (object) */
  parameters: Record<string, unknown>;
  readOnly: boolean;
  /** Costly or destructive action (batch generation, delete, overwrite export) that needs confirm */
  needsConfirm: boolean;
  /** Dynamic checks run before entering the project write queue. False ends the turn. */
  prepare?(args: Record<string, unknown>, ctx: OpenTvToolContext, callId: string): Promise<boolean>;
  execute(args: unknown, ctx: OpenTvToolContext, onUpdate?: (text: string) => void): Promise<OpenTvToolResult>;
}

export interface AgentModelInfo {
  id: string;
  name: string;
  contextWindow?: number;
  maxTokens?: number;
  reasoning: boolean;
  input: Array<'text' | 'image'>;
  isDefault: boolean;
}

/** Where models and keys come from. The local implementation reads the vela login; a hosted build swaps in a platform one. Keys stay in server memory. */
export interface AgentModelSource {
  providerId?: string;
  id: string;
  /** For example https://amr-link.open-design.ai/v1 */
  baseUrl(): Promise<string | undefined>;
  apiKey(): Promise<string | undefined>;
  workspaceId?(): Promise<string | undefined>;
  /**
   * Set for Sign in with ChatGPT: it takes Responses requests, and its key
   * rotates, so consent is bound to this account name instead.
   */
  chatGptAccount?(): Promise<string | undefined>;
  listModels(signal?: AbortSignal): Promise<AgentModelInfo[]>;
}

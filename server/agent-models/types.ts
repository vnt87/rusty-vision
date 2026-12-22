import type { AgentId } from '../../shared/agent-models.ts';
export type * from '../../shared/agent-models.ts';

export type FileFormat = 'toml' | 'json' | 'jsonc' | 'yaml';

/** A change to one field of a config file. An undefined value deletes the field. */
export interface FieldEdit {
  path: (string | number)[];
  value: unknown | undefined;
  /** The value contains a key: mask it in previews and logs, and never store the original in the state file */
  secret?: boolean;
}

export interface FileEdit {
  /** Absolute path */
  file: string;
  format: FileFormat;
  edits: FieldEdit[];
  /** The file holds a key: write it as 0600 (tighten as far as possible on Windows) */
  private?: boolean;
}

export interface AgentContext {
  home: string;
  env: Record<string, string | undefined>;
  platform: 'darwin' | 'win32' | 'linux';
  readText(file: string): Promise<string | null>;
  exists(file: string): Promise<boolean>;
}

export interface SwitchTarget {
  /** Link root URL without /v1, for example https://amr-link.open-design.ai */
  linkBaseUrl: string;
  apiKey: string;
  /** Selected model ID (as returned by Link /v1/models) */
  model: string;
  /** Every selectable model ID for the agent's model list */
  models: string[];
}

export interface DetectResult {
  installed: boolean;
  version?: string;
  /** Config files of this agent (absolute paths), including ones that do not exist */
  configFiles: string[];
  /** Why it is unsupported, for example too old or overridden by organisation policy */
  unsupportedReason?: string;
  notes: string[];
}

export interface AgentAdapter {
  id: AgentId;
  displayName: string;
  detect(ctx: AgentContext): Promise<DetectResult>;
  /** Build the changes for a switch from the current file contents; describes them only, writes nothing */
  planEnable(ctx: AgentContext, target: SwitchTarget): Promise<FileEdit[]>;
  /** Read back after switching: the fields really hold the expected values */
  verify(ctx: AgentContext, target: SwitchTarget): Promise<{ ok: boolean; problems: string[] }>;
  /** Hint shown to the user, for example "Start a new Codex session to apply" */
  restartHint: string;
}

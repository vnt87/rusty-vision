import { BRAND } from '../../shared/brand.ts';
import { constants } from 'node:fs';
import { lstat, open, realpath } from 'node:fs/promises';
import { homedir } from 'node:os';
import path from 'node:path';
import { isAgentAssetPath } from '../../shared/agent-import.ts';
import { parseWorkflowScope } from '../../shared/workflow-scope.ts';
import type { TurnGuard } from './turn-guard.ts';
import type { CanvasNode } from '../../shared/types.ts';
import type { ProjectStore } from '../projects/store.ts';

export class AgentImportError extends Error {}

const guidance = 'Drag ordinary files into the chat, or write the full file path in quotes in this message. Sensitive files cannot be imported.';
const importCommand = /^(?:hãy giúp tôi\s+|giúp tôi\s+|hãy\s+|please\s+)?(?:nhập|thêm|dùng|sử dụng|tải lên|nạp|đính kèm|import\b|add\b|use\b|load\b|attach\b)/iu;

// Only the raw current user turn can grant a local read. The model receives
// project references, never a tool for opening a path supplied in tool arguments.
export async function importTurnFiles(store: ProjectStore, projectId: string, text: string, signal: AbortSignal) {
  const input = text.trim();
  if (!importCommand.test(input) && !/^(?:hãy )?đưa .+(?:vào|làm)/iu.test(input) && !/^(?:["'“]?)(?:~?\/|[a-z]:[\\/])/i.test(input)) return text;
  if (/không|đừng|chớ|cấm|hủy|\?|\b(?:not|don't|never|avoid)\b/iu.test(input)) return text;
  const matches = input.matchAll(/(?:^|[\s,:]|nhập|thêm|dùng|tải lên)(?:["'“]((?:~?\/|[a-z]:[\\/])[^"'”\r\n]+)["'”]|((?:~?\/|[a-z]:[\\/])[^\s,"'”]+))/giu);
  let result = input;
  for (const match of matches) {
    const raw = match[1] ?? match[2];
    // Slash commands in prose are not filenames. Quoted paths still validate.
    if (!match[1] && /^\/[\w-]+$/.test(raw)) continue;
    if (store.hosted) {
      throw new AgentImportError(`${BRAND.displayName} cannot import server-local paths.`
        + ' / Upload the file or select an asset in the current project. Server paths are unavailable.');
    }
    try {
      signal.throwIfAborted();
      const file = raw.startsWith('~/') ? path.join(homedir(), raw.slice(2)) : raw;
      if (!path.isAbsolute(file) || /^(?:\\\\|\/\/)|(?:^|[\\/])\.\.(?:[\\/]|$)/.test(raw) ||
          !isAgentAssetPath(raw) || file.slice(path.parse(file).root.length).includes(':')) throw Error();
      const canonical = await realpath(file);
      if (!isAgentAssetPath(canonical) ||
          path.relative(await realpath(path.dirname(file)), canonical) !== path.basename(file) ||
          (await lstat(file)).isSymbolicLink()) throw Error();
      const handle = await open(canonical, constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0) | (constants.O_NONBLOCK ?? 0));
      try {
        const info = await handle.stat();
        const current = await lstat(canonical);
        if (!info.isFile() || info.nlink !== 1 || info.ino !== current.ino || info.dev !== current.dev ||
            await realpath(canonical) !== canonical) throw Error();
        signal.throwIfAborted();
        const asset = await store.importAssetFile(projectId, canonical,
          { filename: path.basename(file), source: 'local' }, { handle, signal });
        result = result.replace(raw, asset.relativePath);
      } finally {
        await handle.close();
      }
    } catch {
      signal.throwIfAborted();
      throw new AgentImportError(guidance);
    }
  }
  return result;
}

export function requiresConfirmation(name: string, args: Record<string, unknown>) {
  switch (name) {
    case 'opentv_batch_build_workflow': return args.replaceExisting === true;
    case 'opentv_stage_update': return Boolean(args.presetId) && !args.glbRelativePath;
    case 'opentv_build_3d_sculta':
    case 'opentv_render_3d_views':
    case 'opentv_run_node':
    case 'opentv_run_workflow':
    case 'opentv_delete_node':
    case 'opentv_disconnect_nodes':
    case 'opentv_extract_entities': return true;
    default: return false;
  }
}

function currentCommand(text: string) {
  return text.trim().replace(/[.!]$/, '').replace(/^(?:hãy giúp tôi |giúp tôi |hãy |please\s+)/iu, '').trim();
}

const selectedRun = /^(?:(?:chạy|thực thi)(?: lại)?(?: các)? nút (?:đã|đang) chọn|(?:re)?run (?:the )?selected nodes?)$/iu;
const workflowRun = /^(?:(?:dựa trên (?:kịch bản|cốt truyện|phân cảnh|câu chuyện)(?: mới| đã sửa)?,\s*)?(?:chạy|thực thi)(?: lại)? (?:toàn bộ quy trình|cả quy trình|quy trình|tất cả (?:các )?nút)|(?:re)?run (?:the )?(?:whole workflow|workflow|all nodes))$/iu;

// A selection is a reference, never implicit permission to expand the run.
export function workflowPreflight(guard: TurnGuard, text: string, args: Record<string, unknown>) {
  const command = currentCommand(text);
  const issue = guard.workflowIssue(args, selectedRun.test(command));
  if (issue) return issue;
  if (workflowRun.test(command) && !guard.binding.executionScope) return 'scope';
}

// Only the current user's direct instruction for one selected target can
// increase the version count. Tool arguments and history cannot opt in.
export function requestedVideoVersions(text: string, selected: string[]) {
  if (selected.length !== 1) return 1;
  const command = currentCommand(text).replace(/\.$/, '');
  const vi = command.replace(/^xác nhận rồi mới chạy (?:các )?nút(?: video)? (?:đã|đang) chọn,\s*/iu, '');
  const count = /^(?:tạo|làm)\s*(10|[2-9]|hai|ba|bốn|năm|sáu|bảy|tám|chín|mười)\s*(?:phiên bản|bản)(?: video)?$/iu.exec(vi)?.[1];
  if (count) return Number(count) || ['hai', 'ba', 'bốn', 'năm', 'sáu', 'bảy', 'tám', 'chín', 'mười'].indexOf(count.toLowerCase()) + 2;
  const en = /^(?:generate|make|create) ([a-z]+|10|[2-9]) (?:video )?(?:versions|variants|takes)$/i.exec(command)?.[1];
  if (!en) return 1;
  const words = ['two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten'];
  return Number(en) || words.indexOf(en.toLowerCase()) + 2;
}

// Match a complete imperative, never a substring of a question, negative,
// example or quoted instruction. Spend each named target at most once.
export function turnAuthorization(text: string, selected: string[], nodes: CanvasNode[], canvasId?: string, scope?: 'all' | 'selected') {
  const remaining = new Set<string>();
  const command = currentCommand(text);
  const action = /^(xóa|gỡ|tạo|chạy|thực thi|delete\b|remove\b|generate\b|run\b)\s*(.+)$/iu.exec(command);
  const deletion = Boolean(action && /^(xóa|gỡ|delete|remove)$/iu.test(action[1]));
  const target = action?.[2].trim() ?? '';
  const group = /^(?:(?:các|những)\s+)?(\d+|một|hai|ba|bốn|năm|sáu|bảy|tám|chín|mười)?\s*(video|ảnh|hình ảnh|nút)(?:\s+(?:này|đã chọn|đang chọn))?$/iu.exec(target);
  if (group || /^(?:nút này|nút đã chọn|nút đang chọn|this node|(?:the )?selected nodes?)$/iu.test(target)) {
    const count = group?.[1];
    const size = count ? Number(count) || ['không', 'một', 'hai', 'ba', 'bốn', 'năm', 'sáu', 'bảy', 'tám', 'chín', 'mười'].indexOf(count.toLowerCase()) : undefined;
    const kind = group?.[2].toLowerCase() === 'video' ? 'video' : /ảnh|hình/iu.test(target) ? 'image' : undefined;
    const candidates = nodes.filter(n => (!kind || n.type === kind) &&
      (selected.length ? selected.includes(n.id) : Boolean(size && kind && target.toLowerCase().endsWith('này'))));
    if (candidates.length && (size ? candidates.length === size : selected.length === candidates.length) &&
        (!/^(?:video|ảnh|hình ảnh|nút) này$|this node/iu.test(target) || candidates.length === 1)) {
      for (const node of candidates) remaining.add(node.id);
    }
  } else if (action && !/[?"“”'\n]|không|đừng|chớ|hủy|cấm|\b(?:not|never)\b/iu.test(target)) {
    const parts = target.replace(/^(?:(?:các )?nút\s+|(?:the )?nodes?\s+)/iu, '').split(/,|\s+and\s+|\s+và\s+/iu);
    for (const part of parts) {
      const matches = nodes.filter(n => [n.id, n.data.label].includes(part.trim()));
      if (matches.length !== 1) { remaining.clear(); break; }
      remaining.add(matches[0].id);
    }
  }
  // Only an explicit scope and matching imperative can grant a workflow rerun.
  let scopedRun = selectedRun.test(command) ? 'selected' : workflowRun.test(command) && scope;
  if (workflowRun.test(command)) remaining.clear();
  return (name: string, args: Record<string, unknown>) => {
    if (args.canvasId && args.canvasId !== canvasId) return false;
    if (name === 'opentv_run_workflow' && scopedRun) {
      let targets;
      try { targets = parseWorkflowScope(args); } catch { return false; }
      if (scopedRun === 'selected' && ('all' in targets || targets.nodeIds.some(id => !selected.includes(id)))) return false;
      scopedRun = false;
      remaining.clear();
      return true;
    }
    if (!action) return false;
    if (deletion) return name === 'opentv_delete_node' && remaining.delete(String(args.nodeId));
    if (name === 'opentv_run_node') {
      const granted = remaining.delete(String(args.nodeId));
      if (granted) scopedRun = false;
      return granted;
    }
    if (name !== 'opentv_run_workflow') return false;
    const ids = args.nodeIds;
    if (!Array.isArray(ids) || !ids.length || new Set(ids).size !== ids.length || !ids.every(id => remaining.has(id))) return false;
    for (const id of ids) remaining.delete(id);
    return true;
  };
}

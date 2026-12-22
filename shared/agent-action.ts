import type { AgentToolEvent } from './agent-types.ts';
import { normalizeOpenTvToolName } from './agent-utils.ts';

// Persist the reason separately so the timeline can render historical turns in either locale.
const reasons = {
  denied: ['You declined this action. It did not run.', 'Bạn đã từ chối thao tác này nên nó không chạy.'],
  chargeDenied: ['You declined the potential charges. The action did not run.', 'Bạn đã từ chối khoản phí có thể phát sinh nên thao tác không chạy.'],
  expired: ['Confirmation timed out after 2 minutes. The action did not run. Send the request again to retry.',
    'Đã quá 2 phút chờ xác nhận nên thao tác không chạy. Hãy gửi lại yêu cầu rồi xác nhận kịp thời.'],
  unverified: ['Could not verify approval. The action did not run.', 'Không xác minh được kết quả xác nhận nên thao tác không chạy.'],
  scope: ['Workflow not run. Choose “Selected nodes only” or “Allow all this turn” in the execution scope menu, then send again.',
    'Quy trình chưa chạy. Hãy chọn “Chỉ các nút đã chọn” hoặc “Cho phép cả sơ đồ lượt này” trong phạm vi chạy rồi gửi lại.'],
  selection: ['Workflow not run. Select the intended nodes and choose “Selected nodes only”, then send again.',
    'Quy trình chưa chạy. Hãy chọn các nút cần chạy, chọn “Chỉ các nút đã chọn” rồi gửi lại.'],
};
export type ActionBlockReason = keyof typeof reasons;

export function actionBlockMessage(reason: ActionBlockReason, vi = false) {
  return reasons[reason][vi ? 1 : 0];
}

export function mayUseCredits(tool?: string) {
  return tool === 'opentv_run_workflow' || tool === 'opentv_run_node' || tool === 'opentv_extract_entities';
}

// Older sessions also persisted the success label on failed and pending calls.
export function generationLabel(event: Pick<AgentToolEvent, 'tool' | 'status' | 'summary'>, reason?: ActionBlockReason, vi = false) {
  const tool = normalizeOpenTvToolName(event.tool);
  const workflow = tool === 'opentv_run_workflow' || tool === 'run_workflow';
  if (!workflow && tool !== 'opentv_run_node' && tool !== 'run_node') return undefined;
  if (event.status === 'completed') {
    return workflow ? vi ? 'Đã chạy quy trình canvas' : 'Executed canvas workflow'
      : vi ? 'Đã tạo kết quả cho nút' : 'Generated node output';
  }
  if (event.status === 'running') {
    return workflow ? vi ? 'Chạy quy trình canvas' : 'Run canvas workflow'
      : vi ? 'Tạo kết quả cho nút' : 'Generate node output';
  }
  const blocked = reason || /outside the authorized scope|only the explicitly authorized nodes|whole-canvas permission|no fallback is authorized|required provider .* has no credentials|not approved|denied|declined|blocked/i.test(event.summary ?? '');
  if (workflow) return blocked ? vi ? 'Quy trình bị chặn' : 'Workflow blocked' : vi ? 'Quy trình chạy thất bại' : 'Workflow failed';
  return blocked ? vi ? 'Việc tạo cho nút bị chặn' : 'Node generation blocked' : vi ? 'Tạo cho nút thất bại' : 'Node generation failed';
}

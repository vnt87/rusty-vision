import type { AgentExplicitSettings, AgentMessage, AgentSession } from '../../shared/types.ts';

type Media = 'image' | 'video' | 'audio';
type Source = Partial<Record<Media, string>>;
type Decision = { key: string; value: string; messageId: string };
const media = ['image', 'video', 'audio'] as const;
const providerNames = new Map([
  ['atlascloud', 'atlascloud'], ['opendesign', 'opendesign-account'], ['opendesign-account', 'opendesign-account'],
  ['fal', 'fal'], ['fal.ai', 'fal'], ['wavespeed', 'wavespeed'], ['wavespeedai', 'wavespeed'],
  ['openai', 'openai'], ['openrouter', 'openrouter'], ['gemini', 'gemini'], ['local-minimax-h3', 'local-minimax-h3'],
]);

// Keep punctuation inside quotes/code from turning examples into separate instructions.
// Slice the original text so unclassified history (including quotes) stays intact.
function* clauses(content: string) {
  const masked = content.replace(
    /```[\s\S]*?(?:```|$)|~~~[\s\S]*?(?:~~~|$)|`[^`\n]*`|“[^”]*”|"[^"\n]*"|(?<=^|\n)[ \t]*>[^\n]*/g,
    match => '\0'.repeat(match.length),
  );
  const separated = masked.replace(/\.(?=\s)/g, '\u0001');
  for (const match of separated.matchAll(/[^\u0001!?;\n]+[\u0001!?;]?|[\u0001!?;\n]+/g)) {
    const sentence = content.slice(match.index, match.index + match[0].length);
    if (/[<>?“”"`]|~~~|nếu|giả sử|liệu|có nên|hay không|trừ khi|\b(if|could|would|unless)\b/iu.test(sentence)) {
      yield { part: sentence, text: '' };
      continue;
    }
    let affected: readonly Media[] = media;
    let once = false;
    for (const part of sentence.split(/(?<=,)/)) {
      const text = part.trim().replace(/[.;,!]$/, '').trim();
      const kinds = media.filter(type => ({
        image: /ảnh|tranh|vẽ|images?/iu, video: /videos?/iu, audio: /âm thanh|lồng tiếng|audio/iu,
      })[type].test(text));
      // "ảnh không dùng A, đổi sang B" changes images only. A new sentence resets the scope.
      if (kinds.length) affected = kinds;
      if (/^(?:lượt này|lần này|chỉ lượt này|this turn)/iu.test(text)) once = true;
      yield { part, text, affected, once };
    }
  }
}

// Open-ended production decisions use the explicit "xác nhận name: value" form below.
const preserveTarget = /^(?:cảnh(?: quay)? (?:\d{1,5}|một|hai|ba|bốn|năm)|lời dẫn|video gốc|lồng tiếng|nhạc nền|phong cách(?: vẽ)?|nhân vật|phụ đề|lời thoại|khung đầu|khung cuối|voiceover|original|soundtrack|shot \d+)$/iu;

export class AgentSettingsConflict extends Error {}

// Project only explicit user statements. Never mine model responses, file contents,
// node labels or defaults for permissions. Replay the saved log so edits/corrections
// supersede an individual fact without a second, independently mutable memory store.
export function resolveTurnDecisions(
  history: AgentMessage[], current: AgentMessage, session: Pick<AgentSession, 'agentId' | 'modelId' | 'mode'>,
  selected: string[], archived: Decision[] = [],
) {
  const settings = current.explicitSettings;
  validateSettings(settings, session, selected);
  const facts = new Map<string, Decision>();
  const sources: Source = {};
  for (const { key, value, messageId } of archived) {
    facts.set(key, { key, value, messageId });
    for (const type of media) if (key === type + 'Provider') sources[type] = value;
  }
  const prior: AgentMessage[] = [];
  const currentPins: Source = {};
  const temporary: Source = {};
  const denied = new Map<Media, Set<string>>();

  for (const msg of [...history, current]) {
    if (msg.role !== 'user') {
      // Tool use can split one answer across multiple messages. Its user
      // prompt may also have been projected entirely into confirmed decisions.
      if (msg.role === 'assistant' && (msg.content.trim() || msg.toolCalls?.length)) prior.push(msg);
      continue;
    }
    const put = (key: string, value?: string) => {
      facts.delete(key);
      if (value) facts.set(key, { key, value: value.slice(0, 240), messageId: msg.id });
    };
    const remaining: string[] = [];
    for (const { part, text, affected = media, once } of clauses(msg.content)) {
      if (!text) {
        remaining.push(part);
        continue;
      }
      const source = text
        .replace(/^(?:phim này|dự án này|cả dự án|từ nay|lượt này|lần này|chỉ lượt này|this turn),?\s*/iu, '')
        .replace(/^(?:hình ảnh|ảnh|video|âm thanh|lồng tiếng|vẽ|phương tiện|và|tạo|images?|videos?|audio|and|,|\s)+/iu, '')
        .match(/^(chỉ dùng|chỉ sử dụng|bắt buộc dùng|đổi sang|chuyển sang|use only|switch to|không dùng|đừng dùng|không sử dụng|do not use|don't use)(.{1,72})$/iu);
      const provider = source && providerNames.get(source[2].trim()
        .replace(/^(?:(?:api\s*key|khóa(?: api)?|tài khoản|gói đăng ký)\s+|my\s+)/iu, '').replace(/(?:\s+của tôi|api\s*key|key)$/iu, '')
        .toLowerCase().replace(/\s/g, ''));
      const clear = /^(?:bỏ|hủy) (?:giới hạn|khóa) (?:nguồn|nhà cung cấp)(?: (?:hình ảnh|ảnh|video|âm thanh|phương tiện))?$|^clear (?:media )?provider$/iu.test(text);
      if (provider || clear) {
        const negative = /^(?:không|đừng|do)/iu.test(source?.[1] ?? '');
        const correction = /^(?:đổi sang|chuyển sang|switch to)/iu.test(source?.[1] ?? '');
        for (const type of affected) {
          const key = type + 'Provider';
          if (negative && provider) {
            if (msg === current) {
              if (!denied.has(type)) denied.set(type, new Set());
              denied.get(type)!.add(provider);
            } else if (!once && sources[type] === provider) {
              delete sources[type];
              put(key);
            }
          } else if (provider) {
            if (msg === current) {
              const changes = once ? temporary : currentPins;
              if (changes[type] && changes[type] !== provider && !correction) {
                throw new AgentSettingsConflict('This turn names more than one generation source. Please confirm and send again.');
              }
              changes[type] = provider;
            }
            if (!once) {
              sources[type] = provider;
              put(key, provider);
            }
          } else {
            delete currentPins[type];
            delete temporary[type];
            delete sources[type];
            put(key);
          }
        }
        continue;
      }
      // Named confirmations work for arbitrary production decisions, e.g.
      // "xác nhận trang phục: áo khoác đỏ", "bỏ xác nhận trang phục".
      const confirm = text.match(/^(?:xác nhận|khóa|confirm)\s*([^:=]{1,32})[:=]\s*(.+)$/iu);
      const revoke = text.match(/^(?:bỏ xác nhận|mở khóa|hủy xác nhận|forget)\s*(.{1,32})$/iu);
      if (confirm || revoke) {
        put('user:' + (confirm ?? revoke)![1].trim(), confirm?.[2]);
        continue;
      }
      const preserved = text.match(/^(?:giữ nguyên|giữ lại|khóa|keep (?:the original )?)\s*(.{1,48})$|^(.{1,48}?)\s*(?:đã chốt|đã xác nhận|không đổi|giữ nguyên)$/iu);
      const change = text.match(/^(?:làm lại|sửa|tạo lại|mở khóa|không giữ|change |redo )\s*(.{1,48})$/iu);
      if (preserved || change) {
        const objects = (preserved?.[1] || preserved?.[2] || change?.[1] || '').split(/,| và | and /)
          .map(item => item.trim().replace(/^toàn bộ\s+/iu, ''));
        if (change || !objects.every(target => preserveTarget.test(target))) remaining.push(part);
        for (const target of objects) {
          if (preserveTarget.test(target)) put('preserve:' + target.toLowerCase(), change ? undefined : target);
        }
        continue;
      }
      remaining.push(part);
    }
    const content = remaining.join('');
    if (msg !== current && content.trim()) prior.push({ ...msg, content });
  }

  const pending = { ...currentPins, ...temporary };
  if (settings?.requiredProviderId) {
    if (Object.values(pending).some(id => id !== settings.requiredProviderId)) {
      throw new AgentSettingsConflict('The message and the menu ask for different media sources. Make them match and send again.');
    }
    for (const type of media) pending[type] = settings.requiredProviderId;
  }
  for (const type of media) {
    const active = pending[type] ?? sources[type];
    const excluded = denied.get(type);
    if (excluded && (!active || excluded.has(active))) {
      throw new AgentSettingsConflict('This turn excludes the current media source. Choose another source and send again.');
    }
    if (pending[type]) facts.delete(type + 'Provider');
  }
  const decisions = [...facts.values()];
  return {
    prior,
    // Keep the evidence bounded. A turn override masks an older pin for this turn only.
    decisions: [
      ...decisions.filter(d => !d.key.includes(':')),
      ...decisions.filter(d => d.key.includes(':')).slice(-20),
    ],
    requiredProviderIds: { ...sources, ...pending },
  };
}

function validateSettings(
  settings: AgentExplicitSettings | undefined,
  session: Pick<AgentSession, 'agentId' | 'modelId' | 'mode'>, selected: string[],
) {
  if (settings === undefined) return;
  const valid = settings && typeof settings === 'object' && !Array.isArray(settings)
    && Object.keys(settings).every(key => ['agentId', 'mode', 'modelId', 'executionScope', 'requiredProviderId'].includes(key))
    && (['agentId', 'mode', 'modelId'] as const).every(key => settings[key] === undefined || settings[key] === session[key])
    && (settings.executionScope === undefined || settings.executionScope === 'all'
      || (settings.executionScope === 'selected' && selected.length > 0))
    && (settings.requiredProviderId === undefined || (typeof settings.requiredProviderId === 'string'
      && /^[\w.-]{1,100}$/.test(settings.requiredProviderId)));
  if (!valid) throw new AgentSettingsConflict('This turn\'s settings do not match what was sent. Check the agent, model, run scope and source.');
}

// Compact each canvas/host independently and retain original message IDs.
// Replay only the evicted portion, so edits in the visible tail can supersede it.
export function compactDecisions(session: AgentSession, evicted: AgentMessage[]) {
  let saved = session.compactedDecisions ?? [];
  const groups = new Map<string, AgentMessage[]>();
  for (const msg of evicted) {
    if (msg.role !== 'user' || !msg.agentId || !msg.canvasId) continue;
    const key = JSON.stringify([msg.agentId, msg.canvasId]);
    const group = groups.get(key) ?? [];
    group.push(msg);
    groups.set(key, group);
  }
  for (const history of groups.values()) {
    const agentId = history[0].agentId!;
    const canvasId = history[0].canvasId!;
    const match = (item: typeof saved[number]) => item.canvasId === canvasId && item.agentId === agentId;
    const { decisions } = resolveTurnDecisions(history, {
      id: '', role: 'user', content: '', createdAt: '',
    }, session, [], saved.filter(match));
    saved = [...saved.filter(item => !match(item)), ...decisions.map(d => ({ ...d, agentId, canvasId }))];
  }
  return saved;
}

export const ALLOWED_TOOLS = [
  'find_roles',
  'tailor_cv',
  'show_apply_pack',
  'read_flow_state',
  'read_prepared_output',
] as const;

export type AllowedTool = (typeof ALLOWED_TOOLS)[number];

const ALLOWED = new Set<string>(ALLOWED_TOOLS);
const FORBIDDEN_TOKENS = new Set(['submit', 'send', 'pay', 'sign']);
export const RELAY_PERMISSION_KINDS = new Set(['read']);
export const OPEN_PERMISSION_KINDS = new Set(['read', 'search', 'fetch', 'think']);

const PROTOCOL_METHODS = new Set([
  'initialize',
  'authenticate',
  'logout',
  'session/new',
  'session/load',
  'session/list',
  'session/resume',
  'session/close',
  'session/delete',
  'session/prompt',
  'session/cancel',
  'session/set_mode',
  'session/set_config_option',
  'session/set_title',
  'session/update',
  'session/request_permission',
  'fs/read_text_file',
]);

export type JsonRpcMessage = {
  jsonrpc?: string;
  id?: string | number | null;
  method?: string;
  params?: unknown;
  result?: unknown;
  error?: { code: number; message: string; data?: unknown };
};

export type PolicyDecision =
  | { action: 'forward' }
  | { action: 'refuse'; reason: string };

export const asRecord = (value: unknown): Record<string, unknown> | null =>
  value !== null && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;

export const nameTokens = (name: string): string[] => {
  const spaced = name.replace(/([a-z0-9])([A-Z])/g, '$1 $2');
  return spaced
    .split(/[^A-Za-z0-9]+/)
    .filter(Boolean)
    .map((token) => token.toLowerCase());
};

export const hasForbiddenToken = (name: string): boolean =>
  nameTokens(name).some((token) => FORBIDDEN_TOKENS.has(token));

const pushName = (names: string[], value: unknown) => {
  if (typeof value === 'string' && value.length > 0) names.push(value);
};

export const namesIn = (message: JsonRpcMessage): string[] => {
  const names: string[] = [];
  pushName(names, message.method);
  const params = asRecord(message.params);
  if (!params) return names;
  pushName(names, params['name']);
  pushName(names, params['tool']);
  pushName(names, params['toolName']);
  const toolCall = asRecord(params['toolCall']);
  if (toolCall) {
    pushName(names, toolCall['name']);
    pushName(names, toolCall['title']);
  }
  const update = asRecord(params['update']);
  if (update) {
    pushName(names, update['name']);
    pushName(names, update['title']);
  }
  return names;
};

export const blockedMethod = (method: string | undefined): boolean => {
  if (!method) return false;
  return method === 'fs/write_text_file' || method.startsWith('terminal/');
};

const toolNameOf = (message: JsonRpcMessage): string | null => {
  const method = message.method ?? '';
  if (method === 'tools/call' || method === 'tools/invoke') {
    const params = asRecord(message.params);
    return typeof params?.['name'] === 'string' ? params['name'] : '';
  }
  if (ALLOWED.has(method)) return method;
  if (method && !method.includes('/') && !PROTOCOL_METHODS.has(method)) return method;
  const params = asRecord(message.params);
  if (typeof params?.['name'] === 'string' && (method === 'tools/call' || !method)) {
    return params['name'];
  }
  return null;
};

export const decide = (message: JsonRpcMessage): PolicyDecision => {
  if (blockedMethod(message.method)) {
    return { action: 'refuse', reason: `refused blocked method: ${message.method}` };
  }
  for (const name of namesIn(message)) {
    if (hasForbiddenToken(name)) {
      return { action: 'refuse', reason: `refused forbidden name: ${name}` };
    }
  }
  const tool = toolNameOf(message);
  if (tool !== null && !ALLOWED.has(tool)) {
    return { action: 'refuse', reason: `refused unlisted tool: ${tool || '(missing)'}` };
  }
  return { action: 'forward' };
};

export const refuseError = (id: JsonRpcMessage['id'], reason: string): JsonRpcMessage => ({
  jsonrpc: '2.0',
  id: id ?? null,
  error: { code: -32000, message: reason },
});

export const permissionKind = (message: JsonRpcMessage): string => {
  const params = asRecord(message.params);
  const toolCall = asRecord(params?.['toolCall']);
  return typeof toolCall?.['kind'] === 'string' ? toolCall['kind'] : '';
};

export const permissionToolCallId = (message: JsonRpcMessage): string => {
  const params = asRecord(message.params);
  const toolCall = asRecord(params?.['toolCall']);
  return typeof toolCall?.['toolCallId'] === 'string' ? toolCall['toolCallId'] : '';
};

export const toolCallUpdate = (
  message: JsonRpcMessage,
): { toolCallId: string; kind: string } | null => {
  if (message.method !== 'session/update') return null;
  const params = asRecord(message.params);
  const update = asRecord(params?.['update']);
  const type = typeof update?.['sessionUpdate'] === 'string' ? update['sessionUpdate'] : '';
  if (type !== 'tool_call' && type !== 'tool_call_update') return null;
  return {
    toolCallId: typeof update?.['toolCallId'] === 'string' ? update['toolCallId'] : '',
    kind: typeof update?.['kind'] === 'string' ? update['kind'] : '',
  };
};

const optionIdOf = (options: unknown, kinds: readonly string[]): string | null => {
  if (!Array.isArray(options)) return null;
  for (const option of options) {
    const row = asRecord(option);
    if (!row) continue;
    if (typeof row['kind'] === 'string' && kinds.includes(row['kind']) && typeof row['optionId'] === 'string') {
      return row['optionId'];
    }
  }
  return null;
};

export const permissionAnswer = (
  message: JsonRpcMessage,
  choice: 'allow' | 'reject',
): JsonRpcMessage => {
  const params = asRecord(message.params);
  const optionId =
    choice === 'reject'
      ? optionIdOf(params?.['options'], ['reject_once', 'reject_always'])
      : optionIdOf(params?.['options'], ['allow_once', 'allow_always']);
  if (!optionId) {
    return { jsonrpc: '2.0', id: message.id ?? null, result: { outcome: { outcome: 'cancelled' } } };
  }
  return {
    jsonrpc: '2.0',
    id: message.id ?? null,
    result: { outcome: { outcome: 'selected', optionId } },
  };
};

export const rewriteInitialize = (message: JsonRpcMessage): JsonRpcMessage => {
  if (message.method !== 'initialize') return message;
  const params = { ...(asRecord(message.params) ?? {}) };
  const caps = { ...(asRecord(params['clientCapabilities']) ?? {}) };
  const fs = { ...(asRecord(caps['fs']) ?? {}) };
  fs['writeTextFile'] = false;
  fs['readTextFile'] = fs['readTextFile'] === true;
  caps['fs'] = fs;
  caps['terminal'] = false;
  params['clientCapabilities'] = caps;
  return { ...message, params };
};

export const rewriteSessionCwd = (message: JsonRpcMessage, cwd: string): JsonRpcMessage => {
  if (message.method !== 'session/new' && message.method !== 'session/load') return message;
  const params = { ...(asRecord(message.params) ?? {}) };
  params['cwd'] = cwd;
  return { ...message, params };
};

export const slashOperation = (message: JsonRpcMessage): string | null => {
  if (message.method !== 'session/prompt') return null;
  const params = asRecord(message.params);
  const prompt = params?.['prompt'];
  if (!Array.isArray(prompt) || prompt.length === 0) return '';
  const first = asRecord(prompt[0]);
  const text = typeof first?.['text'] === 'string' ? first['text'].trim() : '';
  const match = /^\/([A-Za-z0-9_]+)(?:\s+\{.*\})?$/.exec(text);
  return match?.[1] ?? '';
};

export const decideSlashPrompt = (message: JsonRpcMessage): PolicyDecision => {
  const operation = slashOperation(message);
  if (operation === null) return { action: 'forward' };
  if (!operation) return { action: 'refuse', reason: 'refused slash prompt' };
  if (hasForbiddenToken(operation)) return { action: 'refuse', reason: `refused forbidden name: ${operation}` };
  if (!ALLOWED.has(operation)) return { action: 'refuse', reason: `refused unlisted tool: ${operation}` };
  return { action: 'forward' };
};

export const leavesReadOnlyMode = (message: JsonRpcMessage, readOnlyMode: string | null): boolean => {
  if (message.method !== 'session/set_mode' && message.method !== 'session/set_config_option') return false;
  const params = asRecord(message.params);
  if (message.method === 'session/set_mode') {
    const modeId = typeof params?.['modeId'] === 'string' ? params['modeId'] : '';
    return readOnlyMode === null ? modeId !== '' : modeId !== readOnlyMode;
  }
  const configId = typeof params?.['configId'] === 'string' ? params['configId'] : '';
  const value = typeof params?.['value'] === 'string' ? params['value'] : '';
  if (configId !== 'mode') return false;
  return readOnlyMode === null ? value !== '' : value !== readOnlyMode;
};

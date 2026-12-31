export const ALLOWED_TOOLS = [
  'find_roles',
  'tailor_cv',
  'show_apply_pack',
  'read_flow_state',
  'read_prepared_output',
] as const;

export type AllowedTool = (typeof ALLOWED_TOOLS)[number];

const ALLOWED = new Set<string>(ALLOWED_TOOLS);
const FORBIDDEN = /submit|send|pay|sign/i;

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
  'fs/write_text_file',
  'terminal/create',
  'terminal/output',
  'terminal/release',
  'terminal/wait_for_exit',
  'terminal/kill',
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

const asRecord = (value: unknown): Record<string, unknown> | null =>
  value !== null && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;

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
  for (const name of namesIn(message)) {
    if (FORBIDDEN.test(name)) {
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

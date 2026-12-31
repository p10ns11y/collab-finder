import { stdin, stdout } from 'node:process';

type JsonRpc = {
  jsonrpc?: string;
  id?: string | number | null;
  method?: string;
  params?: Record<string, unknown>;
  result?: unknown;
};

let buffer = '';
let permissionSent = false;
let pendingPromptId: string | number | null = null;

const write = (message: unknown) => {
  stdout.write(`${JSON.stringify(message)}\n`);
};

const handle = (msg: JsonRpc) => {
  if (msg.method === 'initialize' && msg.id !== undefined) {
    write({
      jsonrpc: '2.0',
      id: msg.id,
      result: { protocolVersion: 1, agentCapabilities: { loadSession: false } },
    });
    return;
  }
  if (msg.method === 'session/new' && msg.id !== undefined) {
    write({ jsonrpc: '2.0', id: msg.id, result: { sessionId: 'sess_fixture' } });
    return;
  }
  if (msg.method === 'session/prompt' && msg.id !== undefined) {
    pendingPromptId = msg.id ?? null;
    if (!permissionSent) {
      permissionSent = true;
      write({
        jsonrpc: '2.0',
        id: 9001,
        method: 'session/request_permission',
        params: {
          sessionId: 'sess_fixture',
          toolCall: { toolCallId: 'call_1', name: 'find_roles', title: 'Find roles' },
          options: [
            { optionId: 'allow-once', name: 'Allow once', kind: 'allow_once' },
            { optionId: 'reject-once', name: 'Reject', kind: 'reject_once' },
          ],
        },
      });
    }
    return;
  }
  if (msg.id === 9001 && msg.result) {
    write({
      jsonrpc: '2.0',
      method: 'session/update',
      params: {
        sessionId: 'sess_fixture',
        update: { sessionUpdate: 'agent_message_chunk', content: { type: 'text', text: 'permission-answered' } },
      },
    });
    if (pendingPromptId !== null) {
      write({ jsonrpc: '2.0', id: pendingPromptId, result: { stopReason: 'end_turn' } });
      pendingPromptId = null;
    }
  }
};

stdin.setEncoding('utf8');
stdin.on('data', (chunk: string) => {
  buffer += chunk;
  let newline = buffer.indexOf('\n');
  while (newline >= 0) {
    const line = buffer.slice(0, newline).trim();
    buffer = buffer.slice(newline + 1);
    if (line) handle(JSON.parse(line) as JsonRpc);
    newline = buffer.indexOf('\n');
  }
});

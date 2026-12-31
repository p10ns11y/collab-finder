import { writeFileSync } from 'node:fs';
import { stdin, stdout } from 'node:process';

writeFileSync('agent.pid', String(process.pid));

type JsonRpc = {
  jsonrpc?: string;
  id?: string | number | null;
  method?: string;
  params?: Record<string, unknown>;
  result?: unknown;
};

let buffer = '';
let pendingPromptId: string | number | null = null;

const write = (message: unknown) => {
  stdout.write(`${JSON.stringify(message)}\n`);
};

const promptText = (params: Record<string, unknown> | undefined): string => {
  const prompt = params?.['prompt'];
  if (!Array.isArray(prompt) || prompt.length === 0) return 'read';
  const first = prompt[0];
  if (first && typeof first === 'object' && 'text' in first && typeof first.text === 'string') return first.text;
  return 'read';
};

const askPermission = (kind: string, id: number) => {
  write({
    jsonrpc: '2.0',
    id,
    method: 'session/request_permission',
    params: {
      sessionId: 'sess_fixture',
      toolCall: { toolCallId: `call_${kind}`, name: kind === 'read' ? 'find_roles' : `${kind}_tool`, title: kind, kind },
      options: [
        { optionId: 'allow-once', name: 'Allow once', kind: 'allow_once' },
        { optionId: 'reject-once', name: 'Reject', kind: 'reject_once' },
      ],
    },
  });
};

const handle = (msg: JsonRpc) => {
  if (msg.method === 'initialize' && msg.id !== undefined) {
    write({
      jsonrpc: '2.0',
      id: msg.id,
      result: {
        protocolVersion: 1,
        agentCapabilities: { loadSession: false },
        cwd: process.cwd(),
        clientCapabilities: msg.params?.['clientCapabilities'] ?? null,
      },
    });
    return;
  }
  if (msg.method === 'session/new' && msg.id !== undefined) {
    write({
      jsonrpc: '2.0',
      id: msg.id,
      result: { sessionId: 'sess_fixture', cwd: msg.params?.['cwd'] ?? process.cwd() },
    });
    return;
  }
  if (msg.method === 'session/set_mode' && msg.id !== undefined) {
    write({ jsonrpc: '2.0', id: msg.id, result: {} });
    return;
  }
  if ((msg.method === 'fs/write_text_file' || msg.method?.startsWith('terminal/')) && msg.id !== undefined) {
    write({ jsonrpc: '2.0', id: msg.id, result: { ok: true } });
    return;
  }
  if (msg.method === 'session/prompt' && msg.id !== undefined) {
    pendingPromptId = msg.id ?? null;
    const text = promptText(msg.params);
    if (text === 'execute' || text === 'edit') {
      askPermission(text, text === 'execute' ? 9002 : 9003);
      return;
    }
    if (text === 'bare-execute') {
      write({
        jsonrpc: '2.0',
        method: 'session/update',
        params: {
          sessionId: 'sess_fixture',
          update: {
            sessionUpdate: 'tool_call',
            toolCallId: 'call_bare_execute',
            title: 'run',
            kind: 'execute',
            status: 'in_progress',
          },
        },
      });
      return;
    }
    if (text === 'write-fs') {
      write({ jsonrpc: '2.0', id: 9101, method: 'fs/write_text_file', params: { path: 'x', content: 'y' } });
      return;
    }
    if (text === 'term') {
      write({ jsonrpc: '2.0', id: 9102, method: 'terminal/create', params: { command: 'true' } });
      return;
    }
    askPermission('read', 9001);
    return;
  }
  if ((msg.id === 9001 || msg.id === 9002 || msg.id === 9003) && (msg.result || msg.error)) {
    const outcome = msg.result && typeof msg.result === 'object' ? (msg.result as { outcome?: { optionId?: string } }).outcome : undefined;
    write({
      jsonrpc: '2.0',
      method: 'session/update',
      params: {
        sessionId: 'sess_fixture',
        update: {
          sessionUpdate: 'agent_message_chunk',
          content: { type: 'text', text: `permission-answered:${outcome?.optionId ?? 'error'}` },
        },
      },
    });
    if (pendingPromptId !== null) {
      write({ jsonrpc: '2.0', id: pendingPromptId, result: { stopReason: 'end_turn' } });
      pendingPromptId = null;
    }
    return;
  }
  if ((msg.id === 9101 || msg.id === 9102) && msg.error) {
    write({
      jsonrpc: '2.0',
      method: 'session/update',
      params: {
        sessionId: 'sess_fixture',
        update: { sessionUpdate: 'agent_message_chunk', content: { type: 'text', text: 'blocked-method' } },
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

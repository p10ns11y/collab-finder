import { stdin, stdout } from 'node:process';
import { callHarnessTool, HARNESS_TOOLS, SiSession } from './si-session.ts';

type JsonRpc = { jsonrpc?: string; id?: string | number | null; method?: string; params?: Record<string, unknown> };

const session = new SiSession();

const write = (message: unknown) => {
  stdout.write(`${JSON.stringify(message)}\n`);
};

const ok = (id: JsonRpc['id'], result: unknown) => write({ jsonrpc: '2.0', id, result });
const fail = (id: JsonRpc['id'], code: number, message: string) => write({ jsonrpc: '2.0', id, error: { code, message } });

const handle = (msg: JsonRpc) => {
  if (!msg.method) return;
  if (msg.method === 'notifications/initialized' || msg.method === 'initialized') return;
  if (msg.id === undefined) return;
  switch (msg.method) {
    case 'initialize':
      ok(msg.id, {
        protocolVersion: '2024-11-05',
        capabilities: { tools: {} },
        serverInfo: { name: 'kanithanj-si-flow', version: '0.1.0' },
      });
      return;
    case 'ping':
      ok(msg.id, {});
      return;
    case 'tools/list':
      ok(msg.id, { tools: HARNESS_TOOLS });
      return;
    case 'tools/call': {
      const name = typeof msg.params?.['name'] === 'string' ? msg.params['name'] : '';
      const args = msg.params?.['arguments'];
      const input = args && typeof args === 'object' && !Array.isArray(args) ? args as Record<string, unknown> : {};
      const payload = callHarnessTool(session, name, input);
      ok(msg.id, { content: [{ type: 'text', text: JSON.stringify(payload) }], structuredContent: payload, isError: typeof payload['error'] === 'string' });
      return;
    }
    default:
      fail(msg.id, -32601, `method not found: ${msg.method}`);
  }
};

let buffer = '';
let pendingLength: number | null = null;

const consume = () => {
  while (true) {
    if (pendingLength !== null) {
      if (Buffer.byteLength(buffer, 'utf8') < pendingLength) return;
      const body = buffer.slice(0, pendingLength);
      buffer = buffer.slice(pendingLength);
      pendingLength = null;
      handle(JSON.parse(body) as JsonRpc);
      continue;
    }
    if (buffer.startsWith('Content-Length:')) {
      const split = buffer.indexOf('\r\n\r\n');
      if (split < 0) return;
      const header = buffer.slice(0, split);
      const match = /Content-Length:\s*(\d+)/i.exec(header);
      pendingLength = match ? Number(match[1]) : 0;
      buffer = buffer.slice(split + 4);
      continue;
    }
    const nl = buffer.indexOf('\n');
    if (nl < 0) return;
    const line = buffer.slice(0, nl).trim();
    buffer = buffer.slice(nl + 1);
    if (!line) continue;
    handle(JSON.parse(line) as JsonRpc);
  }
};

stdin.setEncoding('utf8');
stdin.on('data', chunk => {
  buffer += chunk;
  consume();
});
stdin.on('end', () => process.exit(0));

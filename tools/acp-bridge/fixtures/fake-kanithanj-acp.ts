import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { stdin, stdout } from 'node:process';

writeFileSync(
  join(process.cwd(), 'spawn-record.json'),
  JSON.stringify({
    argv: process.argv.slice(2),
    envKeys: Object.keys(process.env).sort(),
    cwd: process.cwd(),
  }),
);

type JsonRpc = {
  jsonrpc?: string;
  id?: string | number | null;
  method?: string;
  params?: Record<string, unknown>;
};

let buffer = '';

const write = (message: unknown) => {
  stdout.write(`${JSON.stringify(message)}\n`);
};

const handle = (msg: JsonRpc) => {
  if (msg.method === 'initialize' && msg.id !== undefined) {
    write({
      jsonrpc: '2.0',
      id: msg.id,
      result: { protocolVersion: 1, agentCapabilities: { loadSession: false }, cwd: process.cwd() },
    });
    return;
  }
  if (msg.method === 'session/new' && msg.id !== undefined) {
    write({ jsonrpc: '2.0', id: msg.id, result: { sessionId: 'sess_kanithanj', cwd: msg.params?.['cwd'] ?? process.cwd() } });
    return;
  }
  if (msg.method === 'session/prompt' && msg.id !== undefined) {
    write({ jsonrpc: '2.0', id: msg.id, result: { stopReason: 'end_turn' } });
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

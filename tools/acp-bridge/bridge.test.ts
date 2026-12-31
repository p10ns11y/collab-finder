import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { request } from 'node:http';
import { connect } from 'node:net';
import { networkInterfaces } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { originAllowed, PUBLIC_ORIGIN } from './origin.ts';
import { ALLOWED_TOOLS, decide } from './policy.ts';
import { startBridge, BIND_HOST, DEFAULT_PORT } from './bridge.ts';

const here = dirname(fileURLToPath(import.meta.url));
const fixture = join(here, 'fixtures/fake-acp-agent.ts');

const start = () =>
  startBridge({
    port: 0,
    stdioCommand: process.execPath,
    stdioArgs: [fixture],
  });

type Handshake = { status: number; socket?: import('node:net').Socket };

const handshake = (port: number, origin: string | undefined, token: string | undefined): Promise<Handshake> =>
  new Promise((resolve, reject) => {
    const key = randomBytes(16).toString('base64');
    const headers: Record<string, string> = {
      Connection: 'Upgrade',
      Upgrade: 'websocket',
      'Sec-WebSocket-Version': '13',
      'Sec-WebSocket-Key': key,
    };
    if (origin !== undefined) headers.Origin = origin;
    const path = token === undefined ? '/' : `/?token=${encodeURIComponent(token)}`;
    const req = request({ host: BIND_HOST, port, path, headers });
    req.on('upgrade', (_res, socket) => resolve({ status: 101, socket }));
    req.on('response', (res) => {
      res.resume();
      resolve({ status: res.statusCode ?? 0 });
    });
    req.on('error', () => resolve({ status: 403 }));
    req.end();
  });

const maskFrame = (text: string): Buffer => {
  const payload = Buffer.from(text, 'utf8');
  const mask = randomBytes(4);
  let header: Buffer;
  if (payload.length < 126) {
    header = Buffer.alloc(2);
    header[1] = 0x80 | payload.length;
  } else {
    header = Buffer.alloc(4);
    header[1] = 0x80 | 126;
    header.writeUInt16BE(payload.length, 2);
  }
  header[0] = 0x81;
  const masked = Buffer.alloc(payload.length);
  for (let i = 0; i < payload.length; i++) masked[i] = payload[i]! ^ mask[i % 4]!;
  return Buffer.concat([header, mask, masked]);
};

const readTextFrame = (socket: import('node:net').Socket): Promise<string> =>
  new Promise((resolve, reject) => {
    let buffer = Buffer.alloc(0);
    const onData = (chunk: Buffer) => {
      buffer = Buffer.concat([buffer, chunk]);
      if (buffer.length < 2) return;
      let length = buffer[1]! & 0x7f;
      let offset = 2;
      if (length === 126) {
        if (buffer.length < 4) return;
        length = buffer.readUInt16BE(2);
        offset = 4;
      }
      if (buffer.length < offset + length) return;
      socket.off('data', onData);
      resolve(buffer.subarray(offset, offset + length).toString('utf8'));
    };
    socket.on('data', onData);
    socket.on('error', reject);
  });

test('origin check accepts the public site and loopback dev origins', () => {
  assert.equal(originAllowed(PUBLIC_ORIGIN), true);
  assert.equal(originAllowed('http://localhost:5173'), true);
  assert.equal(originAllowed('http://127.0.0.1:4173'), true);
});

test('origin check rejects missing and other origins', () => {
  assert.equal(originAllowed(undefined), false);
  assert.equal(originAllowed('https://example.com'), false);
  assert.equal(originAllowed('http://localhost'), false);
  assert.equal(originAllowed('https://localhost:5173'), false);
});

test('allowlist is the read and prepare set', () => {
  assert.deepEqual([...ALLOWED_TOOLS], [
    'find_roles',
    'tailor_cv',
    'show_apply_pack',
    'read_flow_state',
    'read_prepared_output',
  ]);
  assert.equal(decide({ method: 'find_roles' }).action, 'forward');
  assert.equal(decide({ method: 'tools/call', params: { name: 'read_flow_state' } }).action, 'forward');
});

test('forbidden and unlisted tools are refused', () => {
  for (const name of ['submit_application', 'send_flow_event', 'pay_invoice', 'sign_pack', 'write_file']) {
    const decision = decide({ method: 'tools/call', params: { name } });
    assert.equal(decision.action, 'refuse', name);
  }
});

test('handshake rejects missing origin, missing token, wrong token and reused token', async () => {
  const bridge = await start();
  try {
    const missingOrigin = await handshake(bridge.port, undefined, bridge.token);
    assert.equal(missingOrigin.status, 403);
    const otherOrigin = await handshake(bridge.port, 'https://example.com', bridge.token);
    assert.equal(otherOrigin.status, 403);
    const missingToken = await handshake(bridge.port, PUBLIC_ORIGIN, undefined);
    assert.equal(missingToken.status, 403);
    const wrongToken = await handshake(bridge.port, PUBLIC_ORIGIN, '00'.repeat(32));
    assert.equal(wrongToken.status, 403);
    const first = await handshake(bridge.port, PUBLIC_ORIGIN, bridge.token);
    assert.equal(first.status, 101);
    first.socket?.destroy();
    const reused = await handshake(bridge.port, PUBLIC_ORIGIN, bridge.token);
    assert.equal(reused.status, 403);
    const local = await start();
    try {
      const dev = await handshake(local.port, 'http://localhost:5173', local.token);
      assert.equal(dev.status, 101);
      dev.socket?.destroy();
    } finally {
      await local.close();
    }
  } finally {
    await bridge.close();
  }
});

test('forbidden websocket calls return a JSON-RPC error', async () => {
  const bridge = await start();
  try {
    const opened = await handshake(bridge.port, PUBLIC_ORIGIN, bridge.token);
    assert.equal(opened.status, 101);
    const socket = opened.socket!;
    socket.write(maskFrame(JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'submit_now' } })));
    const reply = JSON.parse(await readTextFrame(socket)) as { error?: { message: string } };
    assert.match(reply.error?.message ?? '', /refused/);
    socket.destroy();
  } finally {
    await bridge.close();
  }
});

test('permission requests wait for the page and are not auto-approved', async () => {
  const bridge = await start();
  try {
    const opened = await handshake(bridge.port, PUBLIC_ORIGIN, bridge.token);
    const socket = opened.socket!;
    socket.write(maskFrame(JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'session/prompt', params: { sessionId: 'sess_fixture', prompt: [] } })));
    const first = JSON.parse(await readTextFrame(socket)) as { method?: string; id?: number };
    assert.equal(first.method, 'session/request_permission');
    assert.equal(first.id, 9001);
    socket.write(
      maskFrame(
        JSON.stringify({
          jsonrpc: '2.0',
          id: 9001,
          result: { outcome: { outcome: 'selected', optionId: 'reject-once' } },
        }),
      ),
    );
    const answered = JSON.parse(await readTextFrame(socket)) as { method?: string; params?: { update?: { content?: { text?: string } } } };
    const promptDone = answered.method === 'session/update' ? answered : JSON.parse(await readTextFrame(socket));
    const update = (promptDone as { params?: { update?: { content?: { text?: string } } } }).params?.update;
    assert.equal(update?.content?.text, 'permission-answered');
    socket.destroy();
  } finally {
    await bridge.close();
  }
});

test('server binds to 127.0.0.1 only', async () => {
  const bridge = await start();
  try {
    const address = bridge.server.address();
    assert.ok(address && typeof address !== 'string');
    assert.equal(address.address, '127.0.0.1');
    assert.equal(bridge.host, BIND_HOST);
    const remote = Object.values(networkInterfaces())
      .flat()
      .find((entry) => entry && entry.family === 'IPv4' && !entry.internal);
    if (!remote) {
      await new Promise<void>((resolve, reject) => {
        const socket = connect({ host: '0.0.0.0', port: bridge.port }, () => {
          socket.end();
          reject(new Error('non-loopback connect succeeded'));
        });
        socket.on('error', () => resolve());
      });
      return;
    }
    await new Promise<void>((resolve, reject) => {
      const socket = connect({ host: remote.address, port: bridge.port }, () => {
        socket.end();
        reject(new Error(`connected on ${remote.address}`));
      });
      socket.on('error', () => resolve());
    });
  } finally {
    await bridge.close();
  }
});

test('cli prints a pairing token and binds the documented default host', async () => {
  const entry = join(here, 'dist/bridge.js');
  const child = spawn(process.execPath, [entry, '--port', '0', '--stdio-command', process.execPath, '--stdio-arg', fixture], {
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  const output = await new Promise<string>((resolve, reject) => {
    let text = '';
    const timer = setTimeout(() => reject(new Error('cli start timed out')), 5000);
    child.stdout?.on('data', (chunk) => {
      text += String(chunk);
      if (text.includes('listening on')) {
        clearTimeout(timer);
        resolve(text);
      }
    });
    child.on('error', reject);
  });
  child.kill();
  assert.match(output, /pairing token: [0-9a-f]{64}/);
  assert.match(output, /listening on 127\.0\.0\.1:/);
  assert.equal(DEFAULT_PORT, 17321);
  assert.equal(createHash('sha256').update('x').digest().length, 32);
});

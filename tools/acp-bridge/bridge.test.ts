import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { chmodSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { request } from 'node:http';
import { connect } from 'node:net';
import { networkInterfaces, tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnArgs } from './agents.ts';
import { decidePermission } from './decision.ts';
import { originAllowed, PUBLIC_ORIGIN } from './origin.ts';
import { ALLOWED_TOOLS, decide, hasForbiddenToken, rewriteInitialize } from './policy.ts';
import { createSandbox } from './sandbox.ts';
import { createSandboxBoundary } from './sandbox-boundary.ts';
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

type WsFrame = { opcode: number; payload: Buffer };

class FrameReader {
  readonly #socket: import('node:net').Socket;
  #buffer = Buffer.alloc(0);
  readonly #waiting: Array<(frame: WsFrame) => void> = [];

  constructor(socket: import('node:net').Socket) {
    this.#socket = socket;
    socket.on('data', (chunk: Buffer) => {
      this.#buffer = Buffer.concat([this.#buffer, chunk]);
      this.#drain();
    });
  }

  next(): Promise<string> {
    return this.#nextFrame().then((frame) => frame.payload.toString('utf8'));
  }

  nextClose(): Promise<{ code: number; reason: string }> {
    return this.#nextFrame().then((frame) => {
      assert.equal(frame.opcode, 0x8);
      const code = frame.payload.length >= 2 ? frame.payload.readUInt16BE(0) : 1005;
      const reason = frame.payload.length > 2 ? frame.payload.subarray(2).toString('utf8') : '';
      return { code, reason };
    });
  }

  #nextFrame(): Promise<WsFrame> {
    return new Promise((resolve, reject) => {
      this.#waiting.push(resolve);
      this.#socket.once('error', reject);
      this.#drain();
    });
  }

  #drain(): void {
    while (this.#waiting.length > 0) {
      const frame = this.#take();
      if (frame === null) return;
      this.#waiting.shift()?.(frame);
    }
  }

  #take(): WsFrame | null {
    if (this.#buffer.length < 2) return null;
    let length = this.#buffer[1]! & 0x7f;
    let offset = 2;
    if (length === 126) {
      if (this.#buffer.length < 4) return null;
      length = this.#buffer.readUInt16BE(2);
      offset = 4;
    }
    if (this.#buffer.length < offset + length) return null;
    const frame = {
      opcode: this.#buffer[0]! & 0x0f,
      payload: this.#buffer.subarray(offset, offset + length),
    };
    this.#buffer = this.#buffer.subarray(offset + length);
    return frame;
  }
}

const openPage = async (port: number, token: string) => {
  const opened = await handshake(port, PUBLIC_ORIGIN, token);
  assert.equal(opened.status, 101);
  const socket = opened.socket!;
  return { socket, frames: new FrameReader(socket) };
};

const send = (socket: import('node:net').Socket, message: unknown) => {
  socket.write(maskFrame(JSON.stringify(message)));
};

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

test('forbidden names match whole tokens, not substrings', () => {
  assert.equal(hasForbiddenToken('design'), false);
  assert.equal(hasForbiddenToken('assign'), false);
  assert.equal(hasForbiddenToken('submitForm'), true);
  assert.equal(hasForbiddenToken('send_email'), true);
  assert.equal(hasForbiddenToken('pay-now'), true);
  assert.equal(decide({ method: 'tools/call', params: { name: 'design' } }).action, 'refuse');
  assert.match(
    (decide({ method: 'tools/call', params: { name: 'design' } }) as { reason: string }).reason,
    /unlisted/,
  );
  assert.equal(decide({ method: 'tools/call', params: { name: 'assign' } }).action, 'refuse');
  assert.match(
    (decide({ method: 'tools/call', params: { name: 'assign' } }) as { reason: string }).reason,
    /unlisted/,
  );
  for (const name of ['submitForm', 'send_email', 'pay-now']) {
    const decision = decide({ method: 'tools/call', params: { name } });
    assert.equal(decision.action, 'refuse', name);
    assert.match((decision as { reason: string }).reason, /forbidden/, name);
  }
});

test('initialize capabilities are rewritten to deny writes and terminals', () => {
  const rewritten = rewriteInitialize({
    method: 'initialize',
    params: { clientCapabilities: { fs: { readTextFile: true, writeTextFile: true }, terminal: true } },
  });
  const caps = (rewritten.params as { clientCapabilities: { fs: { writeTextFile: boolean; readTextFile: boolean }; terminal: boolean } })
    .clientCapabilities;
  assert.equal(caps.fs.writeTextFile, false);
  assert.equal(caps.fs.readTextFile, true);
  assert.equal(caps.terminal, false);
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
    const { socket, frames } = await openPage(bridge.port, bridge.token);
    send(socket, { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'submit_now' } });
    const reply = JSON.parse(await frames.next()) as { error?: { message: string } };
    assert.match(reply.error?.message ?? '', /refused/);
    socket.destroy();
  } finally {
    await bridge.close();
  }
});

test('read permission requests wait for the page', async () => {
  const bridge = await start();
  try {
    const { socket, frames } = await openPage(bridge.port, bridge.token);
    send(socket, { jsonrpc: '2.0', id: 1, method: 'session/prompt', params: { sessionId: 'sess_fixture', prompt: [] } });
    const first = JSON.parse(await frames.next()) as { method?: string; id?: number };
    assert.equal(first.method, 'session/request_permission');
    assert.equal(first.id, 9001);
    send(socket, {
      jsonrpc: '2.0',
      id: 9001,
      result: { outcome: { outcome: 'selected', optionId: 'reject-once' } },
    });
    const answered = JSON.parse(await frames.next()) as { method?: string; params?: { update?: { content?: { text?: string } } } };
    const promptDone = answered.method === 'session/update' ? answered : JSON.parse(await frames.next());
    const update = (promptDone as { params?: { update?: { content?: { text?: string } } } }).params?.update;
    assert.equal(update?.content?.text, 'permission-answered:reject-once');
    socket.destroy();
  } finally {
    await bridge.close();
  }
});

test('page allow on execute or edit permission is still denied', async () => {
  const bridge = await start();
  try {
    const { socket, frames } = await openPage(bridge.port, bridge.token);
    send(socket, {
      jsonrpc: '2.0',
      id: 1,
      method: 'session/prompt',
      params: { sessionId: 'sess_fixture', prompt: [{ type: 'text', text: 'execute' }] },
    });
    const executeUpdate = JSON.parse(await frames.next()) as { method?: string; params?: { update?: { content?: { text?: string } } } };
    assert.equal(executeUpdate.method, 'session/update');
    assert.equal(executeUpdate.params?.update?.content?.text, 'permission-answered:reject-once');
    const executeDone = JSON.parse(await frames.next()) as { id?: number; result?: { stopReason?: string } };
    assert.equal(executeDone.id, 1);
    assert.equal(executeDone.result?.stopReason, 'end_turn');
    send(socket, {
      jsonrpc: '2.0',
      id: 9002,
      result: { outcome: { outcome: 'selected', optionId: 'allow-once' } },
    });
    const denied = JSON.parse(await frames.next()) as { error?: { message: string } };
    assert.match(denied.error?.message ?? '', /refused permission answer/);
    send(socket, {
      jsonrpc: '2.0',
      id: 2,
      method: 'session/prompt',
      params: { sessionId: 'sess_fixture', prompt: [{ type: 'text', text: 'edit' }] },
    });
    const editUpdate = JSON.parse(await frames.next()) as { method?: string; params?: { update?: { content?: { text?: string } } } };
    assert.equal(editUpdate.params?.update?.content?.text, 'permission-answered:reject-once');
    const editDone = JSON.parse(await frames.next()) as { id?: number; result?: { stopReason?: string } };
    assert.equal(editDone.id, 2);
    send(socket, {
      jsonrpc: '2.0',
      id: 9003,
      result: { outcome: { outcome: 'selected', optionId: 'allow-once' } },
    });
    const editDenied = JSON.parse(await frames.next()) as { error?: { message: string } };
    assert.match(editDenied.error?.message ?? '', /refused permission answer/);
    socket.destroy();
  } finally {
    await bridge.close();
  }
});

test('terminal/create and fs/write_text_file are refused in both directions', async () => {
  const bridge = await start();
  try {
    const { socket, frames } = await openPage(bridge.port, bridge.token);
    send(socket, { jsonrpc: '2.0', id: 11, method: 'terminal/create', params: { command: 'true' } });
    const pageTerm = JSON.parse(await frames.next()) as { error?: { message: string } };
    assert.match(pageTerm.error?.message ?? '', /blocked method/);
    send(socket, { jsonrpc: '2.0', id: 12, method: 'fs/write_text_file', params: { path: 'x', content: 'y' } });
    const pageWrite = JSON.parse(await frames.next()) as { error?: { message: string } };
    assert.match(pageWrite.error?.message ?? '', /blocked method/);
    send(socket, {
      jsonrpc: '2.0',
      id: 13,
      method: 'session/prompt',
      params: { sessionId: 'sess_fixture', prompt: [{ type: 'text', text: 'write-fs' }] },
    });
    const agentWrite = JSON.parse(await frames.next()) as { params?: { update?: { content?: { text?: string } } } };
    assert.equal(agentWrite.params?.update?.content?.text, 'blocked-method');
    const writeDone = JSON.parse(await frames.next()) as { id?: number };
    assert.equal(writeDone.id, 13);
    send(socket, {
      jsonrpc: '2.0',
      id: 14,
      method: 'session/prompt',
      params: { sessionId: 'sess_fixture', prompt: [{ type: 'text', text: 'term' }] },
    });
    const agentTerm = JSON.parse(await frames.next()) as { params?: { update?: { content?: { text?: string } } } };
    assert.equal(agentTerm.params?.update?.content?.text, 'blocked-method');
    const termDone = JSON.parse(await frames.next()) as { id?: number };
    assert.equal(termDone.id, 14);
    socket.destroy();
  } finally {
    await bridge.close();
  }
});

test('initialize rewrite and spawned cwd are enforced on the agent', async () => {
  const bridge = await start();
  try {
    assert.equal(existsSync(bridge.cwd), true);
    assert.deepEqual(readdirSync(bridge.cwd).filter((name) => name !== 'agent.pid'), []);
    const { socket, frames } = await openPage(bridge.port, bridge.token);
    send(socket, {
      jsonrpc: '2.0',
      id: 1,
      method: 'initialize',
      params: { protocolVersion: 1, clientCapabilities: { fs: { readTextFile: true, writeTextFile: true }, terminal: true } },
    });
    const init = JSON.parse(await frames.next()) as {
      result?: { cwd?: string; clientCapabilities?: { fs?: { writeTextFile?: boolean }; terminal?: boolean } };
    };
    assert.equal(init.result?.cwd, bridge.cwd);
    assert.equal(init.result?.clientCapabilities?.fs?.writeTextFile, false);
    assert.equal(init.result?.clientCapabilities?.terminal, false);
    send(socket, { jsonrpc: '2.0', id: 2, method: 'session/new', params: { cwd: '/tmp/not-the-sandbox', mcpServers: [] } });
    const created = JSON.parse(await frames.next()) as { result?: { cwd?: string; sessionId?: string } };
    assert.equal(created.result?.cwd, bridge.cwd);
    assert.equal(created.result?.sessionId, 'sess_fixture');
    socket.destroy();
  } finally {
    const cwd = bridge.cwd;
    await bridge.close();
    assert.equal(existsSync(cwd), false);
  }
});

test('set_mode out of read-only is refused', async () => {
  const bridge = await start();
  try {
    const { socket, frames } = await openPage(bridge.port, bridge.token);
    send(socket, { jsonrpc: '2.0', id: 1, method: 'session/new', params: { cwd: '/tmp', mcpServers: [] } });
    await frames.next();
    send(socket, { jsonrpc: '2.0', id: 2, method: 'session/set_mode', params: { sessionId: 'sess_fixture', modeId: 'default' } });
    const mode = JSON.parse(await frames.next()) as { error?: { message: string } };
    assert.match(mode.error?.message ?? '', /refused mode change/);
    send(socket, {
      jsonrpc: '2.0',
      id: 3,
      method: 'session/set_config_option',
      params: { sessionId: 'sess_fixture', configId: 'mode', value: 'acceptEdits' },
    });
    const config = JSON.parse(await frames.next()) as { error?: { message: string } };
    assert.match(config.error?.message ?? '', /refused mode change/);
    socket.destroy();
  } finally {
    await bridge.close();
  }
});

test('sandbox env keeps only PATH, HOME and listed auth keys', () => {
  const sandbox = createSandbox(['XAI_API_KEY'], {
    PATH: '/bin',
    HOME: '/home/user',
    XAI_API_KEY: 'present',
    ANTHROPIC_API_KEY: 'other',
    SECRET: 'nope',
  });
  try {
    assert.deepEqual(Object.keys(sandbox.env).sort(), ['HOME', 'PATH', 'XAI_API_KEY']);
    assert.equal(existsSync(sandbox.cwd), true);
    assert.deepEqual(readdirSync(sandbox.cwd), []);
  } finally {
    sandbox.close();
    assert.equal(existsSync(sandbox.cwd), false);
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

test('permission decisions record a lane and reason', () => {
  assert.deepEqual(decidePermission('edit'), {
    verdict: 'reject',
    lane: 'rule',
    reason: 'Edit, execute and unknown kinds are rejected by rule.',
  });
  assert.deepEqual(decidePermission('execute'), {
    verdict: 'reject',
    lane: 'rule',
    reason: 'Edit, execute and unknown kinds are rejected by rule.',
  });
  assert.equal(decidePermission('read').lane, 'human');
  assert.equal(decidePermission('read').verdict, 'ask');
});

test('auto-reject stores the decision in memory', async () => {
  const bridge = await start();
  try {
    const { socket, frames } = await openPage(bridge.port, bridge.token);
    send(socket, {
      jsonrpc: '2.0',
      id: 1,
      method: 'session/prompt',
      params: { sessionId: 'sess_fixture', prompt: [{ type: 'text', text: 'execute' }] },
    });
    await frames.next();
    await frames.next();
    assert.equal(bridge.decisions.length, 1);
    assert.equal(bridge.decisions[0]?.verdict, 'reject');
    assert.equal(bridge.decisions[0]?.lane, 'rule');
    assert.match(bridge.decisions[0]?.reason ?? '', /rejected by rule/);
    socket.destroy();
  } finally {
    await bridge.close();
  }
});

test('page cannot turn the sandbox off', async () => {
  const bridge = await start();
  try {
    const { socket, frames } = await openPage(bridge.port, bridge.token);
    send(socket, { jsonrpc: '2.0', id: 1, method: 'sandbox/disable', params: {} });
    const reply = JSON.parse(await frames.next()) as { error?: { message: string } };
    assert.match(reply.error?.message ?? '', /sandbox stays enforced/);
    socket.destroy();
  } finally {
    await bridge.close();
  }
});

test('crossings need a label and purpose', () => {
  const sandbox = createSandbox([]);
  try {
    const missingLabel = sandbox.boundary.requestCrossing({
      target: '/tmp/outside',
      purpose: 'agent state store',
      approved: true,
    });
    assert.equal(missingLabel.ok, false);
    const missingPurpose = sandbox.boundary.requestCrossing({
      target: '/tmp/outside',
      label: 'outside',
      approved: true,
    });
    assert.equal(missingPurpose.ok, false);
    const allowed = sandbox.boundary.requestCrossing({
      target: '/tmp/outside',
      label: 'outside',
      purpose: 'agent state store',
      approved: true,
    });
    assert.equal(allowed.ok, true);
    assert.equal(createSandboxBoundary(sandbox.cwd).mode, 'enforced');
  } finally {
    sandbox.close();
  }
});

test('kanithanj spawn args and env use a fake binary', async () => {
  assert.deepEqual(spawnArgs('kanithanj', '/tmp/state.db'), ['--db', '/tmp/state.db']);
  assert.deepEqual(spawnArgs('kanithanj', undefined), []);
  const binDir = mkdtempSync(join(tmpdir(), 'acp-bin-'));
  const dbDir = mkdtempSync(join(tmpdir(), 'acp-db-'));
  const dbPath = join(dbDir, 'state.db');
  writeFileSync(dbPath, '');
  const fake = join(here, 'fixtures/fake-kanithanj-acp.ts');
  const wrapper = join(binDir, 'kanithanj-acp');
  writeFileSync(wrapper, `#!/bin/sh\nexec "${process.execPath}" "${fake}" "$@"\n`);
  chmodSync(wrapper, 0o755);
  const previousPath = process.env.PATH;
  const previousDb = process.env.KANITHANJ_STATE_DB;
  process.env.PATH = `${binDir}:${previousPath ?? ''}`;
  delete process.env.KANITHANJ_STATE_DB;
  const bridge = await startBridge({ agent: 'kanithanj', db: dbPath, port: 0 });
  try {
    const recordPath = join(bridge.cwd, 'spawn-record.json');
    const started = Date.now();
    while (!existsSync(recordPath) && Date.now() - started < 2000) {
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    const record = JSON.parse(readFileSync(recordPath, 'utf8')) as { argv: string[]; envKeys: string[]; cwd: string };
    assert.deepEqual(record.argv, ['--db', dbPath]);
    assert.equal(record.cwd, bridge.cwd);
    assert.deepEqual(
      record.envKeys.filter((key) => key !== 'PATH' && key !== 'HOME' && key !== 'PWD'),
      [],
    );
    const { socket, frames } = await openPage(bridge.port, bridge.token);
    send(socket, {
      jsonrpc: '2.0',
      id: 1,
      method: 'session/prompt',
      params: { sessionId: 'sess_kanithanj', prompt: [{ type: 'text', text: '/submit_now {}' }] },
    });
    const refused = JSON.parse(await frames.next()) as { error?: { message: string } };
    assert.match(refused.error?.message ?? '', /forbidden|slash|unlisted/);
    send(socket, {
      jsonrpc: '2.0',
      id: 2,
      method: 'session/prompt',
      params: { sessionId: 'sess_kanithanj', prompt: [{ type: 'text', text: '/find_roles {}' }] },
    });
    const allowed = JSON.parse(await frames.next()) as { result?: { stopReason?: string } };
    assert.equal(allowed.result?.stopReason, 'end_turn');
    socket.destroy();
  } finally {
    await bridge.close();
    process.env.PATH = previousPath;
    if (previousDb === undefined) delete process.env.KANITHANJ_STATE_DB;
    else process.env.KANITHANJ_STATE_DB = previousDb;
    rmSync(binDir, { recursive: true, force: true });
    rmSync(dbDir, { recursive: true, force: true });
  }
});

test('kanithanj forwards KANITHANJ_STATE_DB when --db is omitted', async () => {
  const binDir = mkdtempSync(join(tmpdir(), 'acp-bin-'));
  const dbDir = mkdtempSync(join(tmpdir(), 'acp-db-'));
  const dbPath = join(dbDir, 'state.db');
  writeFileSync(dbPath, '');
  const fake = join(here, 'fixtures/fake-kanithanj-acp.ts');
  const wrapper = join(binDir, 'kanithanj-acp');
  writeFileSync(wrapper, `#!/bin/sh\nexec "${process.execPath}" "${fake}" "$@"\n`);
  chmodSync(wrapper, 0o755);
  const previousPath = process.env.PATH;
  const previousDb = process.env.KANITHANJ_STATE_DB;
  process.env.PATH = `${binDir}:${previousPath ?? ''}`;
  process.env.KANITHANJ_STATE_DB = dbPath;
  const bridge = await startBridge({ agent: 'kanithanj', port: 0 });
  try {
    const recordPath = join(bridge.cwd, 'spawn-record.json');
    const started = Date.now();
    while (!existsSync(recordPath) && Date.now() - started < 2000) {
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    const record = JSON.parse(readFileSync(recordPath, 'utf8')) as { argv: string[]; envKeys: string[] };
    assert.deepEqual(record.argv, []);
    assert.equal(record.envKeys.includes('KANITHANJ_STATE_DB'), true);
    assert.equal(record.envKeys.includes('XAI_API_KEY'), false);
  } finally {
    await bridge.close();
    process.env.PATH = previousPath;
    if (previousDb === undefined) delete process.env.KANITHANJ_STATE_DB;
    else process.env.KANITHANJ_STATE_DB = previousDb;
    rmSync(binDir, { recursive: true, force: true });
    rmSync(dbDir, { recursive: true, force: true });
  }
});

const waitForFile = async (path: string) => {
  const started = Date.now();
  while (!existsSync(path) && Date.now() - started < 2000) {
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
};

const processAlive = (pid: number): boolean => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

const runCli = (args: string[], env: NodeJS.ProcessEnv = process.env) =>
  new Promise<{ code: number | null; stdout: string; stderr: string }>((resolve, reject) => {
    const child = spawn(process.execPath, [join(here, 'dist/bridge.js'), ...args], {
      env,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let stdout = '';
    let stderr = '';
    const timer = setTimeout(() => {
      child.kill();
      reject(new Error('cli timed out'));
    }, 5000);
    child.stdout?.on('data', (chunk) => {
      stdout += String(chunk);
    });
    child.stderr?.on('data', (chunk) => {
      stderr += String(chunk);
    });
    child.on('error', reject);
    child.on('exit', (code) => {
      clearTimeout(timer);
      resolve({ code, stdout, stderr });
    });
  });

test('bare execute tool_call without permission kills the agent and closes the socket', async () => {
  const bridge = await start();
  try {
    await waitForFile(join(bridge.cwd, 'agent.pid'));
    const pid = Number(readFileSync(join(bridge.cwd, 'agent.pid'), 'utf8'));
    assert.equal(processAlive(pid), true);
    const { socket, frames } = await openPage(bridge.port, bridge.token);
    send(socket, {
      jsonrpc: '2.0',
      id: 1,
      method: 'session/prompt',
      params: { sessionId: 'sess_fixture', prompt: [{ type: 'text', text: 'bare-execute' }] },
    });
    const closed = await frames.nextClose();
    assert.equal(closed.code, 1008);
    assert.match(closed.reason, /unapproved tool call/);
    const started = Date.now();
    while (processAlive(pid) && Date.now() - started < 2000) {
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    assert.equal(processAlive(pid), false);
    assert.equal(bridge.decisions.length, 1);
    assert.equal(bridge.decisions[0]?.verdict, 'reject');
    assert.equal(bridge.decisions[0]?.lane, 'rule');
    assert.equal(bridge.decisions[0]?.kind, 'execute');
    assert.match(bridge.decisions[0]?.reason ?? '', /without a rejected permission/);
    socket.destroy();
  } finally {
    await bridge.close();
  }
});

test('grok without --allow-coding-agent refuses to start', async () => {
  await assert.rejects(() => startBridge({ agent: 'grok', port: 0 }), /needs --allow-coding-agent/);
  const cli = await runCli(['--agent', 'grok', '--port', '0']);
  assert.equal(cli.code, 1);
  assert.match(cli.stderr, /grok needs --allow-coding-agent/);
});

test('grok with --allow-coding-agent prints the warning once', async () => {
  const first = await startBridge({
    agent: 'grok',
    allowCodingAgent: true,
    port: 0,
    stdioCommand: process.execPath,
    stdioArgs: [fixture],
  });
  await first.close();
  const child = spawn(process.execPath, [join(here, 'dist/bridge.js'), '--agent', 'grok', '--allow-coding-agent', '--port', '0'], {
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let stderr = '';
  const warnings = await new Promise<string[]>((resolve, reject) => {
    const timer = setTimeout(() => {
      child.kill();
      reject(new Error('warning timed out'));
    }, 5000);
    child.stderr?.on('data', (chunk) => {
      stderr += String(chunk);
      const lines = stderr.split('\n').filter((line) => line.includes('bypass the bridge permission checks'));
      if (lines.length >= 1) {
        clearTimeout(timer);
        child.kill();
        resolve(lines);
      }
    });
    child.on('exit', () => {
      clearTimeout(timer);
      resolve(stderr.split('\n').filter((line) => line.includes('bypass the bridge permission checks')));
    });
    child.on('error', reject);
  });
  assert.equal(warnings.length, 1);
});

test('omitting --agent selects kanithanj', async () => {
  const binDir = mkdtempSync(join(tmpdir(), 'acp-bin-'));
  const dbDir = mkdtempSync(join(tmpdir(), 'acp-db-'));
  const dbPath = join(dbDir, 'state.db');
  writeFileSync(dbPath, '');
  const fake = join(here, 'fixtures/fake-kanithanj-acp.ts');
  const wrapper = join(binDir, 'kanithanj-acp');
  writeFileSync(wrapper, `#!/bin/sh\nexec "${process.execPath}" "${fake}" "$@"\n`);
  chmodSync(wrapper, 0o755);
  const previousPath = process.env.PATH;
  const previousDb = process.env.KANITHANJ_STATE_DB;
  process.env.PATH = `${binDir}:${previousPath ?? ''}`;
  delete process.env.KANITHANJ_STATE_DB;
  const bridge = await startBridge({ db: dbPath, port: 0 });
  try {
    await waitForFile(join(bridge.cwd, 'spawn-record.json'));
    const record = JSON.parse(readFileSync(join(bridge.cwd, 'spawn-record.json'), 'utf8')) as { argv: string[] };
    assert.deepEqual(record.argv, ['--db', dbPath]);
    const cli = await runCli(['--port', '0']);
    assert.equal(cli.code, 1);
    assert.match(cli.stderr, /kanithanj needs --db or KANITHANJ_STATE_DB/);
  } finally {
    await bridge.close();
    process.env.PATH = previousPath;
    if (previousDb === undefined) delete process.env.KANITHANJ_STATE_DB;
    else process.env.KANITHANJ_STATE_DB = previousDb;
    rmSync(binDir, { recursive: true, force: true });
    rmSync(dbDir, { recursive: true, force: true });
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

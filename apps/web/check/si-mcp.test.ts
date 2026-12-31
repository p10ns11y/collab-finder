import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { HARNESS_TOOLS, PERSON_ONLY_EVENTS } from '../harness/si-session.ts';
import { PAGE_TOOLS } from '../src/tool-catalog.ts';

const root = fileURLToPath(new URL('../../..', import.meta.url));
const server = fileURLToPath(new URL('../harness/si-mcp.ts', import.meta.url));

type Rpc = { jsonrpc: '2.0'; id: number; result?: Record<string, unknown>; error?: { message: string } };

const startClient = () => {
  const child = spawn('node', ['--experimental-strip-types', '--disable-warning=ExperimentalWarning', server], {
    cwd: root,
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  let buf = '';
  const pending = new Map<number, { resolve: (value: Rpc) => void; reject: (err: Error) => void }>();
  child.stdout.setEncoding('utf8');
  child.stdout.on('data', (chunk: string) => {
    buf += chunk;
    while (true) {
      const nl = buf.indexOf('\n');
      if (nl < 0) return;
      const line = buf.slice(0, nl).trim();
      buf = buf.slice(nl + 1);
      if (!line) continue;
      const msg = JSON.parse(line) as Rpc;
      const wait = pending.get(msg.id);
      if (!wait) continue;
      pending.delete(msg.id);
      wait.resolve(msg);
    }
  });
  let nextId = 1;
  const call = (method: string, params?: Record<string, unknown>) => new Promise<Rpc>((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`);
  });
  const tool = async (name: string, args: Record<string, unknown> = {}) => {
    const reply = await call('tools/call', { name, arguments: args });
    assert.equal(reply.error, undefined, reply.error?.message);
    const result = reply.result ?? {};
    const structured = result['structuredContent'];
    if (structured && typeof structured === 'object') return structured as Record<string, unknown>;
    const content = result['content'];
    assert.ok(Array.isArray(content) && content[0] && typeof content[0] === 'object');
    return JSON.parse(String((content[0] as { text: string }).text)) as Record<string, unknown>;
  };
  const close = () => {
    child.stdin.end();
    child.kill();
  };
  return { call, tool, close };
};

test('scripted MCP client prepares a pack and apply stays behind consent', async () => {
  const client = startClient();
  try {
    const init = await client.call('initialize', { protocolVersion: '2024-11-05', capabilities: {}, clientInfo: { name: 'si-mcp-test', version: '0' } });
    assert.equal(init.error, undefined);
    const listed = await client.call('tools/list');
    const tools = (listed.result?.['tools'] as Array<{ name: string; inputSchema: unknown }>) ?? [];
    const names = tools.map(tool => tool.name);
    for (const page of PAGE_TOOLS) {
      assert.ok(names.includes(page.name), `missing parity tool ${page.name}`);
      const listedTool = tools.find(tool => tool.name === page.name);
      assert.deepEqual(listedTool?.inputSchema, page.inputSchema);
    }
    for (const name of ['start_flow', 'read_flow_state', 'send_flow_event', 'read_prepared_output']) {
      assert.ok(names.includes(name), `missing harness tool ${name}`);
    }

    const started = await client.tool('start_flow', { machine: 'flow' });
    assert.equal(started['step'], 'find');
    const afterStart = await client.tool('read_flow_state');
    const nextEvents = afterStart['nextEvents'] as string[];
    assert.ok(nextEvents.includes('MATCHED'));

    const found = await client.tool('find_roles', {
      stateVersion: afterStart['version'],
      description: 'Senior backend engineer with Go and Postgres, distributed systems',
    });
    assert.equal(found['verdict'], 'results');
    const groups = found['groups'] as Record<string, Array<{ id: string }>>;
    const roleId = Object.values(groups).flat()[0]?.id;
    assert.ok(roleId);

    const matched = await client.tool('read_flow_state');
    assert.equal(matched['step'], 'matched');
    assert.ok((matched['nextEvents'] as string[]).includes('TAILOR'));
    assert.ok((matched['nextEvents'] as string[]).includes('PACK'));

    const outline = await client.tool('tailor_cv', { id: roleId });
    assert.equal(outline['roleId'], roleId);
    const tailored = await client.tool('read_flow_state');
    assert.equal(tailored['step'], 'tailored');

    const pack = await client.tool('show_apply_pack', { id: roleId });
    assert.equal(pack['roleId'], roleId);
    assert.equal(pack['applied'], false);
    assert.equal(pack['sent'], false);
    const prepared = await client.tool('read_prepared_output');
    assert.equal(prepared['step'], 'pack');
    assert.ok(prepared['pack']);
    assert.equal(prepared['applied'], false);
    assert.equal(prepared['sent'], false);
    assert.equal(prepared['dryRun'], true);

    const asked = await client.tool('show_apply_pack', { id: roleId, apply: true });
    assert.equal(asked['needsConsent'], true);
    assert.equal(asked['applied'], false);
    const confirming = await client.tool('read_flow_state');
    assert.equal(confirming['step'], 'confirming');
    assert.ok((confirming['nextEvents'] as string[]).includes('CONFIRM'));

    const refused = await client.tool('send_flow_event', { type: 'CONFIRM' });
    assert.equal(refused['refused'], true);
    const stillConfirming = await client.tool('read_flow_state');
    assert.equal(stillConfirming['step'], 'confirming');

    const confirmed = await client.tool('send_flow_event', { type: 'CONFIRM', approval: 'person-approved-dry-run' });
    assert.equal(confirmed['confirmed'], true);
    assert.equal(confirmed['dryRun'], true);
    assert.equal(confirmed['applied'], false);
    assert.equal(confirmed['sent'], false);
    const done = await client.tool('read_prepared_output');
    assert.equal(done['step'], 'postingOpened');
    assert.equal(done['applied'], false);
    assert.equal(done['sent'], false);
  } finally {
    client.close();
  }
});

test('harness MCP tools and WebMCP tools can ask for approval but can never send HE_APPROVES or HE_MOVED', async () => {
  assert.deepEqual([...PERSON_ONLY_EVENTS], ['HE_APPROVES', 'HE_MOVED']);
  const webmcpSource = readFileSync(new URL('../src/webmcp.ts', import.meta.url), 'utf8');
  assert.doesNotMatch(webmcpSource, /\bHE_APPROVES\b|\bHE_MOVED\b/);
  for (const tool of [...HARNESS_TOOLS, ...PAGE_TOOLS]) {
    assert.doesNotMatch(tool.name, /approve|submit|send_move|he_approves|he_moved/i);
  }

  const client = startClient();
  try {
    await client.call('initialize', { protocolVersion: '2024-11-05', capabilities: {}, clientInfo: { name: 'si-mcp-approval-test', version: '0' } });
    const listed = await client.call('tools/list');
    const tools = (listed.result?.['tools'] as Array<{ name: string }>) ?? [];
    assert.ok(tools.length === HARNESS_TOOLS.length);
    for (const tool of tools) {
      assert.doesNotMatch(tool.name, /approve|submit|he_approves|he_moved/i);
    }

    const started = await client.tool('start_flow', { machine: 'direction' });
    assert.equal(started['step'], 'ask');
    await client.tool('send_flow_event', { type: 'DESCRIBE', text: 'Senior backend engineer, Go and Postgres, distributed systems' });
    const pointed = await client.tool('send_flow_event', { type: 'POINTED' });
    assert.ok(pointed['step'] === 'results' || pointed['step'] === 'alternatives');
    await client.tool('send_flow_event', { type: 'PICK' });
    await client.tool('send_flow_event', { type: 'SCREEN_PASS' });
    await client.tool('send_flow_event', { type: 'PREPARE' });
    await client.tool('send_flow_event', { type: 'RESEARCHED' });
    await client.tool('send_flow_event', { type: 'DRAFTED' });
    const awaiting = await client.tool('send_flow_event', { type: 'HE_REVIEWS' });
    assert.equal(awaiting['step'], 'awaitingApproval');
    assert.equal(awaiting['confirming'], true);
    const nextEvents = awaiting['nextEvents'] as string[];
    assert.equal(nextEvents.includes('HE_APPROVES'), false);
    assert.equal(nextEvents.includes('HE_MOVED'), false);

    for (const attempt of [
      { type: 'HE_APPROVES' },
      { type: 'HE_APPROVES', approval: 'agent-self-approve' },
      { type: 'HE_MOVED', record: 'personWord' },
      { type: 'HE_MOVED', record: 'destinationConfirmation' },
    ]) {
      const reply = await client.tool('send_flow_event', attempt);
      assert.equal(reply['refused'], true);
      assert.equal(typeof reply['error'], 'string');
      assert.equal(reply['step'], 'awaitingApproval');
    }

    const after = await client.tool('read_flow_state');
    assert.equal(after['step'], 'awaitingApproval');
    assert.notEqual(after['step'], 'approved');
    assert.notEqual(after['step'], 'moved');
    assert.equal(after['applied'], false);
    assert.equal(after['sent'], false);
  } finally {
    client.close();
  }
});

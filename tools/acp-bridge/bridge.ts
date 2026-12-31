#!/usr/bin/env node
import { createServer, type IncomingMessage, type Server } from 'node:http';
import { pathToFileURL } from 'node:url';
import { AGENT_COMMANDS, isAgentId, type AgentId } from './agents.ts';
import { debugLog, type DebugLog } from './debug-log.ts';
import { originAllowed } from './origin.ts';
import { createPairingToken, PairingSlot } from './pairing.ts';
import {
  asRecord,
  decide,
  leavesReadOnlyMode,
  OPEN_PERMISSION_KINDS,
  permissionAnswer,
  permissionKind,
  refuseError,
  RELAY_PERMISSION_KINDS,
  rewriteInitialize,
  rewriteSessionCwd,
  type JsonRpcMessage,
} from './policy.ts';
import { createSandbox, type Sandbox } from './sandbox.ts';
import { StdioAcpTransport } from './stdio-transport.ts';
import type { AgentTransport } from './transport.ts';
import { acceptUpgrade, rejectUpgrade, WsConnection } from './websocket.ts';

export const DEFAULT_PORT = 17321;
export const BIND_HOST = '127.0.0.1';

export type BridgeOptions = {
  agent?: AgentId;
  port?: number;
  debug?: boolean;
  token?: string;
  transport?: AgentTransport;
  stdioCommand?: string;
  stdioArgs?: string[];
};

export type RunningBridge = {
  port: number;
  host: string;
  token: string;
  cwd: string;
  server: Server;
  close: () => Promise<void>;
};

type CliOptions = {
  agent?: AgentId;
  port: number;
  debug: boolean;
  stdioCommand?: string;
  stdioArgs: string[];
};

const methodOf = (message: JsonRpcMessage): string => message.method ?? (message.error ? 'error' : 'result');

const byteSize = (message: JsonRpcMessage): number => Buffer.byteLength(JSON.stringify(message), 'utf8');

const parseCli = (argv: string[]): CliOptions => {
  const out: CliOptions = { port: DEFAULT_PORT, debug: false, stdioArgs: [] };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]!;
    const next = argv[i + 1];
    if (arg === '--agent' && next) {
      if (!isAgentId(next)) throw new Error('agent must be grok, claude or agy');
      out.agent = next;
      i += 1;
    } else if (arg === '--port' && next) {
      out.port = Number(next);
      i += 1;
    } else if (arg === '--debug') {
      out.debug = true;
    } else if (arg === '--stdio-command' && next) {
      out.stdioCommand = next;
      i += 1;
    } else if (arg === '--stdio-arg' && next) {
      out.stdioArgs.push(next);
      i += 1;
    } else {
      throw new Error(`unknown argument: ${arg}`);
    }
  }
  return out;
};

const agentSpec = (agent: AgentId | undefined) => (agent ? AGENT_COMMANDS[agent] : null);

const makeTransport = (options: BridgeOptions, sandbox: Sandbox): AgentTransport => {
  if (options.transport) return options.transport;
  if (options.stdioCommand) {
    return new StdioAcpTransport({
      command: options.stdioCommand,
      args: options.stdioArgs ?? [],
      cwd: sandbox.cwd,
      env: sandbox.env,
    });
  }
  if (!options.agent) throw new Error('missing --agent');
  const spec = AGENT_COMMANDS[options.agent];
  return new StdioAcpTransport({
    command: spec.command,
    args: spec.args,
    cwd: sandbox.cwd,
    env: sandbox.env,
  });
};

const tokenFromUrl = (url: string | undefined): string | undefined => {
  if (!url) return undefined;
  const parsed = new URL(url, 'http://127.0.0.1');
  return parsed.searchParams.get('token') ?? undefined;
};

export const startBridge = async (options: BridgeOptions = {}): Promise<RunningBridge> => {
  const port = options.port ?? DEFAULT_PORT;
  const token = options.token ?? createPairingToken();
  const pairing = new PairingSlot(token);
  const log: DebugLog = debugLog(Boolean(options.debug));
  const spec = agentSpec(options.agent);
  const sandbox = createSandbox(spec?.envKeys ?? []);
  const readOnlyMode = spec?.readOnlyMode ?? 'plan';
  const transport = makeTransport(options, sandbox);
  await transport.start();

  let page: WsConnection | null = null;
  const pending = new Map<string | number, true>();
  const answered = new Set<string | number>();
  const sessionOpens = new Set<string | number>();
  let nextModeId = 7000;

  const toPage = (message: JsonRpcMessage) => {
    log(methodOf(message), byteSize(message));
    page?.sendText(JSON.stringify(message));
  };

  const toAgent = (message: JsonRpcMessage) => {
    log(methodOf(message), byteSize(message));
    transport.send(message);
  };

  const answerPermission = (message: JsonRpcMessage) => {
    const kind = permissionKind(message);
    if (!OPEN_PERMISSION_KINDS.has(kind)) {
      if (message.id !== undefined && message.id !== null) answered.add(message.id);
      toAgent(permissionAnswer(message, 'reject'));
      return;
    }
    if (RELAY_PERMISSION_KINDS.has(kind)) {
      if (message.id !== undefined && message.id !== null) pending.set(message.id, true);
      toPage(message);
      return;
    }
    if (message.id !== undefined && message.id !== null) answered.add(message.id);
    toAgent(permissionAnswer(message, 'allow'));
  };

  transport.onMessage((message) => {
    if (message.method === 'session/request_permission') {
      answerPermission(message);
      return;
    }
    const decision = decide(message);
    if (decision.action === 'refuse') {
      if (message.id !== undefined) toAgent(refuseError(message.id, decision.reason));
      return;
    }
    if (message.id !== undefined && message.id !== null && sessionOpens.has(message.id)) {
      sessionOpens.delete(message.id);
      const result = asRecord(message.result);
      if (result && typeof result['sessionId'] === 'string' && readOnlyMode) {
        toAgent({
          jsonrpc: '2.0',
          id: nextModeId++,
          method: 'session/set_mode',
          params: { sessionId: result['sessionId'], modeId: readOnlyMode },
        });
      }
    }
    if (typeof message.id === 'number' && message.id >= 7000 && message.id < nextModeId && !message.method) {
      return;
    }
    toPage(message);
  });

  const server = createServer();
  server.on('upgrade', (req: IncomingMessage, socket) => {
    const origin = typeof req.headers.origin === 'string' ? req.headers.origin : undefined;
    if (!originAllowed(origin)) {
      rejectUpgrade(socket, 403, 'Forbidden');
      return;
    }
    if (!pairing.accept(tokenFromUrl(req.url))) {
      rejectUpgrade(socket, 403, 'Forbidden');
      return;
    }
    acceptUpgrade(req, socket);
    page?.close();
    const conn = new WsConnection(socket, {
      onText: (text) => {
        let message: JsonRpcMessage;
        try {
          message = JSON.parse(text) as JsonRpcMessage;
        } catch {
          conn.sendText(JSON.stringify(refuseError(null, 'invalid json')));
          return;
        }
        if (message.id !== undefined && message.id !== null && pending.has(message.id) && !message.method) {
          pending.delete(message.id);
          toAgent(message);
          return;
        }
        if (!message.method && message.id !== undefined && message.id !== null) {
          const reason = answered.has(message.id) ? 'refused permission answer' : 'refused unsolicited result';
          conn.sendText(JSON.stringify(refuseError(message.id, reason)));
          return;
        }
        if (leavesReadOnlyMode(message, readOnlyMode)) {
          conn.sendText(JSON.stringify(refuseError(message.id, 'refused mode change')));
          return;
        }
        const decision = decide(message);
        if (decision.action === 'refuse') {
          conn.sendText(JSON.stringify(refuseError(message.id, decision.reason)));
          return;
        }
        if ((message.method === 'session/new' || message.method === 'session/load') && message.id !== undefined && message.id !== null) {
          sessionOpens.add(message.id);
        }
        toAgent(rewriteSessionCwd(rewriteInitialize(message), sandbox.cwd));
      },
      onClose: () => {
        if (page === conn) page = null;
        for (const id of pending.keys()) {
          toAgent({ jsonrpc: '2.0', id, result: { outcome: { outcome: 'cancelled' } } });
        }
        pending.clear();
      },
    });
    page = conn;
  });

  await new Promise<void>((resolve, reject) => {
    server.once('error', reject);
    server.listen(port, BIND_HOST, () => resolve());
  });

  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('bridge failed to bind');

  return {
    port: address.port,
    host: address.address,
    token,
    cwd: sandbox.cwd,
    server,
    close: async () => {
      page?.close();
      await new Promise<void>((resolve) => server.close(() => resolve()));
      await transport.close();
      sandbox.close();
    },
  };
};

const isMain = process.argv[1] !== undefined && import.meta.url === pathToFileURL(process.argv[1]).href;

if (isMain) {
  const cli = parseCli(process.argv.slice(2));
  const running = await startBridge({
    agent: cli.agent,
    port: cli.port,
    debug: cli.debug,
    stdioCommand: cli.stdioCommand,
    stdioArgs: cli.stdioArgs,
  });
  process.stdout.write(`pairing token: ${running.token}\n`);
  process.stdout.write(`listening on ${running.host}:${running.port}\n`);
}

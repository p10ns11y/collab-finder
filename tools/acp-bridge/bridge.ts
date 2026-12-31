#!/usr/bin/env node
import { createServer, type IncomingMessage, type Server } from 'node:http';
import { pathToFileURL } from 'node:url';
import {
  AGENT_COMMANDS,
  CODING_AGENT_WARNING,
  DEFAULT_AGENT,
  isAgentId,
  spawnArgs,
  type AgentId,
} from './agents.ts';
import { debugDecisionLog, debugLog, type DebugLog, type DecisionLog } from './debug-log.ts';
import { bypassDecision, decidePermission, humanDecision, OPEN_TOOL_KINDS, type RecordedDecision } from './decision.ts';
import { originAllowed } from './origin.ts';
import { createPairingToken, PairingSlot } from './pairing.ts';
import {
  asRecord,
  decide,
  decideSlashPrompt,
  leavesReadOnlyMode,
  permissionAnswer,
  permissionKind,
  permissionToolCallId,
  refuseError,
  rewriteInitialize,
  rewriteSessionCwd,
  toolCallUpdate,
  type JsonRpcMessage,
} from './policy.ts';
import { createSandbox, type Sandbox } from './sandbox.ts';
import { disableAttemptIn } from './sandbox-boundary.ts';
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
  db?: string;
  allowCodingAgent?: boolean;
  transport?: AgentTransport;
  stdioCommand?: string;
  stdioArgs?: string[];
};

export type RunningBridge = {
  port: number;
  host: string;
  token: string;
  cwd: string;
  decisions: readonly RecordedDecision[];
  server: Server;
  close: () => Promise<void>;
};

type CliOptions = {
  agent?: AgentId;
  port: number;
  debug: boolean;
  db?: string;
  allowCodingAgent: boolean;
  stdioCommand?: string;
  stdioArgs: string[];
  disableFlags: Record<string, unknown>;
};

let codingAgentWarningPrinted = false;

const printCodingAgentWarning = (): void => {
  if (codingAgentWarningPrinted) return;
  codingAgentWarningPrinted = true;
  process.stderr.write(`${CODING_AGENT_WARNING}\n`);
};

const resolveAgent = (options: BridgeOptions): AgentId | undefined => {
  if (options.agent) return options.agent;
  if (options.transport || options.stdioCommand) return undefined;
  return DEFAULT_AGENT;
};

const assertCodingAgentAllowed = (agent: AgentId | undefined, allowCodingAgent: boolean | undefined): void => {
  if (!agent) return;
  if (!AGENT_COMMANDS[agent].codingAgent) return;
  if (allowCodingAgent) {
    printCodingAgentWarning();
    return;
  }
  throw new Error(`${agent} needs --allow-coding-agent`);
};

const methodOf = (message: JsonRpcMessage): string => message.method ?? (message.error ? 'error' : 'result');

const byteSize = (message: JsonRpcMessage): number => Buffer.byteLength(JSON.stringify(message), 'utf8');

const parseCli = (argv: string[]): CliOptions => {
  const out: CliOptions = { port: DEFAULT_PORT, debug: false, allowCodingAgent: false, stdioArgs: [], disableFlags: {} };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]!;
    const next = argv[i + 1];
    if (arg === '--agent' && next) {
      if (!isAgentId(next)) throw new Error('agent must be kanithanj, grok, claude or agy');
      out.agent = next;
      i += 1;
    } else if (arg === '--port' && next) {
      out.port = Number(next);
      i += 1;
    } else if (arg === '--db' && next) {
      out.db = next;
      i += 1;
    } else if (arg === '--debug') {
      out.debug = true;
    } else if (arg === '--allow-coding-agent') {
      out.allowCodingAgent = true;
    } else if (arg === '--stdio-command' && next) {
      out.stdioCommand = next;
      i += 1;
    } else if (arg === '--stdio-arg' && next) {
      out.stdioArgs.push(next);
      i += 1;
    } else if (arg === '--no-sandbox' || arg === '--disable-sandbox' || arg === '--sandbox') {
      out.disableFlags[arg] = arg === '--sandbox' ? next ?? true : true;
    } else {
      throw new Error(`unknown argument: ${arg}`);
    }
  }
  return out;
};

const agentSpec = (agent: AgentId | undefined) => (agent ? AGENT_COMMANDS[agent] : null);

const kanithanjDb = (options: BridgeOptions, env: NodeJS.ProcessEnv): string | undefined => {
  if (options.db) return options.db;
  const fromEnv = env['KANITHANJ_STATE_DB'];
  return typeof fromEnv === 'string' && fromEnv.length > 0 ? fromEnv : undefined;
};

const makeTransport = (options: BridgeOptions, sandbox: Sandbox, agent: AgentId | undefined): AgentTransport => {
  if (options.transport) return options.transport;
  if (options.stdioCommand) {
    return new StdioAcpTransport({
      command: options.stdioCommand,
      args: options.stdioArgs ?? [],
      cwd: sandbox.cwd,
      env: sandbox.env,
    });
  }
  if (!agent) throw new Error('missing --agent');
  const spec = AGENT_COMMANDS[agent];
  if (agent === 'kanithanj' && !kanithanjDb(options, sandbox.env)) {
    throw new Error('kanithanj needs --db or KANITHANJ_STATE_DB');
  }
  return new StdioAcpTransport({
    command: spec.command,
    args: spawnArgs(agent, agent === 'kanithanj' ? options.db : undefined),
    cwd: sandbox.cwd,
    env: sandbox.env,
  });
};

const tokenFromUrl = (url: string | undefined): string | undefined => {
  if (!url) return undefined;
  const parsed = new URL(url, 'http://127.0.0.1');
  return parsed.searchParams.get('token') ?? undefined;
};

const queryFromUrl = (url: string | undefined): URLSearchParams => {
  if (!url) return new URLSearchParams();
  return new URL(url, 'http://127.0.0.1').searchParams;
};

export const startBridge = async (options: BridgeOptions = {}): Promise<RunningBridge> => {
  const port = options.port ?? DEFAULT_PORT;
  const token = options.token ?? createPairingToken();
  const pairing = new PairingSlot(token);
  const log: DebugLog = debugLog(Boolean(options.debug));
  const decisionLog: DecisionLog = debugDecisionLog(Boolean(options.debug));
  const agent = resolveAgent(options);
  assertCodingAgentAllowed(agent, options.allowCodingAgent);
  const spec = agentSpec(agent);
  const sandbox = createSandbox(spec?.envKeys ?? []);
  if (disableAttemptIn({ env: process.env })) sandbox.boundary.noteDisableAttempt('bridge.env');
  if (agent === 'kanithanj') {
    const db = kanithanjDb(options, sandbox.env);
    if (!db) {
      sandbox.close();
      throw new Error('kanithanj needs --db or KANITHANJ_STATE_DB');
    }
    const crossing = sandbox.boundary.requestCrossing({
      target: db,
      label: 'outside',
      purpose: 'agent state store',
      approved: true,
      origin: 'bridge.db',
    });
    if (!crossing.ok) {
      sandbox.close();
      throw new Error('state store crossing refused');
    }
  }
  const readOnlyMode = spec ? spec.readOnlyMode : 'plan';
  const slashPrompts = spec?.slashPrompts === true;
  const transport = makeTransport(options, sandbox, agent);
  await transport.start();

  let page: WsConnection | null = null;
  const pending = new Map<string | number, true>();
  const answered = new Set<string | number>();
  const sessionOpens = new Set<string | number>();
  const rejectedToolCalls = new Set<string>();
  const decisions: RecordedDecision[] = [];
  let nextModeId = 7000;

  const record = (message: JsonRpcMessage, decision: ReturnType<typeof decidePermission>) => {
    const row: RecordedDecision = {
      requestId: message.id ?? null,
      kind: permissionKind(message),
      ...decision,
    };
    decisions.push(row);
    decisionLog(row.verdict, row.lane, row.reason);
  };

  const toPage = (message: JsonRpcMessage) => {
    log(methodOf(message), byteSize(message));
    page?.sendText(JSON.stringify(message));
  };

  const toAgent = (message: JsonRpcMessage) => {
    log(methodOf(message), byteSize(message));
    transport.send(message);
  };

  const answerPermission = (message: JsonRpcMessage) => {
    const decision = decidePermission(permissionKind(message));
    record(message, decision);
    if (decision.verdict === 'reject') {
      if (message.id !== undefined && message.id !== null) answered.add(message.id);
      const toolCallId = permissionToolCallId(message);
      if (toolCallId) rejectedToolCalls.add(toolCallId);
      toAgent(permissionAnswer(message, 'reject'));
      return;
    }
    if (decision.verdict === 'ask') {
      if (message.id !== undefined && message.id !== null) pending.set(message.id, true);
      toPage(message);
      return;
    }
    if (message.id !== undefined && message.id !== null) answered.add(message.id);
    toAgent(permissionAnswer(message, 'allow'));
  };

  const stopForBypass = (message: JsonRpcMessage, kind: string) => {
    const decision = bypassDecision();
    decisions.push({ requestId: message.id ?? null, kind, ...decision });
    decisionLog(decision.verdict, decision.lane, decision.reason);
    transport.killNow?.();
    page?.close(1008, 'unapproved tool call');
    page = null;
  };

  transport.onMessage((message) => {
    if (message.method === 'session/request_permission') {
      answerPermission(message);
      return;
    }
    const toolCall = toolCallUpdate(message);
    if (toolCall && !OPEN_TOOL_KINDS.has(toolCall.kind) && !rejectedToolCalls.has(toolCall.toolCallId)) {
      stopForBypass(message, toolCall.kind);
      return;
    }
    if (message.method === 'fs/read_text_file') {
      const params = asRecord(message.params);
      const checked = sandbox.boundary.checkPath(params?.['path'], 'agent.fs.read_text_file');
      if (!checked.ok) {
        if (message.id !== undefined) toAgent(refuseError(message.id, 'refused path outside sandbox'));
        return;
      }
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
    if (disableAttemptIn({ query: queryFromUrl(req.url) })) {
      sandbox.boundary.noteDisableAttempt('page.query');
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
        if (message.method === 'sandbox/disable' || message.method === 'sandbox/set_mode') {
          sandbox.boundary.noteDisableAttempt('page.rpc');
          conn.sendText(JSON.stringify(refuseError(message.id, 'sandbox stays enforced')));
          return;
        }
        if (message.id !== undefined && message.id !== null && pending.has(message.id) && !message.method) {
          pending.delete(message.id);
          const outcome = asRecord(asRecord(message.result)?.['outcome']);
          const optionId = typeof outcome?.['optionId'] === 'string' ? outcome['optionId'] : '';
          record(message, humanDecision(optionId.startsWith('allow')));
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
        if (slashPrompts) {
          const slash = decideSlashPrompt(message);
          if (slash.action === 'refuse') {
            conn.sendText(JSON.stringify(refuseError(message.id, slash.reason)));
            return;
          }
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
    decisions,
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
  try {
    const cli = parseCli(process.argv.slice(2));
    if (disableAttemptIn({ flags: cli.disableFlags })) {
      process.stderr.write('sandbox stays enforced\n');
    }
    const running = await startBridge({
      agent: cli.agent ?? (cli.stdioCommand ? undefined : DEFAULT_AGENT),
      port: cli.port,
      debug: cli.debug,
      db: cli.db,
      allowCodingAgent: cli.allowCodingAgent,
      stdioCommand: cli.stdioCommand,
      stdioArgs: cli.stdioArgs,
    });
    process.stdout.write(`pairing token: ${running.token}\n`);
    process.stdout.write(`listening on ${running.host}:${running.port}\n`);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    process.stderr.write(`${message}\n`);
    process.exit(1);
  }
}

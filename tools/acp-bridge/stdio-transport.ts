import { spawn, type ChildProcess } from 'node:child_process';
import type { AgentTransport, CloseHandler, MessageHandler } from './transport.ts';
import type { JsonRpcMessage } from './policy.ts';

export type StdioSpawn = {
  command: string;
  args: readonly string[];
  cwd?: string;
  env?: NodeJS.ProcessEnv;
};

export class StdioAcpTransport implements AgentTransport {
  readonly #spawn: StdioSpawn;
  #child: ChildProcess | null = null;
  #buffer = '';
  #onMessage: MessageHandler | null = null;
  #onClose: CloseHandler | null = null;

  constructor(spawnSpec: StdioSpawn) {
    this.#spawn = spawnSpec;
  }

  async start(): Promise<void> {
    const child = spawn(this.#spawn.command, [...this.#spawn.args], {
      cwd: this.#spawn.cwd,
      env: this.#spawn.env,
      stdio: ['pipe', 'pipe', 'pipe'],
    });
    this.#child = child;
    child.stdout?.setEncoding('utf8');
    child.stdout?.on('data', (chunk: string) => this.#read(chunk));
    child.on('exit', () => this.#onClose?.());
    await new Promise<void>((resolve, reject) => {
      child.once('spawn', () => resolve());
      child.once('error', reject);
    });
  }

  send(message: JsonRpcMessage): void {
    this.#child?.stdin?.write(`${JSON.stringify(message)}\n`);
  }

  onMessage(handler: MessageHandler): void {
    this.#onMessage = handler;
  }

  onClose(handler: CloseHandler): void {
    this.#onClose = handler;
  }

  killNow(): void {
    const child = this.#child;
    if (!child) return;
    child.kill('SIGTERM');
    const timer = setTimeout(() => {
      if (child.exitCode === null && child.signalCode === null) child.kill('SIGKILL');
    }, 200);
    timer.unref();
  }

  async close(): Promise<void> {
    const child = this.#child;
    this.#child = null;
    if (!child) return;
    child.stdin?.end();
    child.kill();
  }

  #read(chunk: string): void {
    this.#buffer += chunk;
    let newline = this.#buffer.indexOf('\n');
    while (newline >= 0) {
      const line = this.#buffer.slice(0, newline).trim();
      this.#buffer = this.#buffer.slice(newline + 1);
      if (line) this.#emit(line);
      newline = this.#buffer.indexOf('\n');
    }
  }

  #emit(line: string): void {
    try {
      const parsed = JSON.parse(line) as JsonRpcMessage;
      this.#onMessage?.(parsed);
    } catch {
      return;
    }
  }
}

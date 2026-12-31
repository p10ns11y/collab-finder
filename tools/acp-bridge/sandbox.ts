import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createSandboxBoundary, type SandboxBoundary } from './sandbox-boundary.ts';

export type Sandbox = {
  cwd: string;
  env: NodeJS.ProcessEnv;
  boundary: SandboxBoundary;
  close: () => void;
};

const pick = (source: NodeJS.ProcessEnv, keys: readonly string[]): NodeJS.ProcessEnv => {
  const env: NodeJS.ProcessEnv = {};
  for (const key of keys) {
    const value = source[key];
    if (typeof value === 'string' && value.length > 0) env[key] = value;
  }
  return env;
};

export const createSandbox = (authKeys: readonly string[], source: NodeJS.ProcessEnv = process.env): Sandbox => {
  const cwd = mkdtempSync(join(tmpdir(), 'acp-bridge-'));
  const env = pick(source, ['PATH', 'HOME', ...authKeys]);
  const boundary = createSandboxBoundary(cwd);
  return {
    cwd,
    env,
    boundary,
    close: () => {
      rmSync(cwd, { recursive: true, force: true });
    },
  };
};

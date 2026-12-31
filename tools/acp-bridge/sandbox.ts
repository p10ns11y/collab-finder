import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

export type Sandbox = {
  cwd: string;
  env: NodeJS.ProcessEnv;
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
  return {
    cwd,
    env,
    close: () => {
      rmSync(cwd, { recursive: true, force: true });
    },
  };
};

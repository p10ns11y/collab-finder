import { spawnSync } from 'node:child_process';
import { chmodSync, existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const tscCandidates = [
  join(here, '../../apps/desktop/node_modules/typescript/bin/tsc'),
  join(here, '../../node_modules/typescript/bin/tsc'),
];
const tsc = tscCandidates.find((path) => existsSync(path));
if (!tsc) {
  console.error('typescript compiler not found');
  process.exit(1);
}

const compiled = spawnSync(process.execPath, [tsc, '-p', join(here, 'tsconfig.json')], {
  cwd: here,
  encoding: 'utf8',
  stdio: 'inherit',
});
if ((compiled.status ?? 1) !== 0) process.exit(compiled.status ?? 1);

const bin = join(here, 'dist/bridge.js');
const body = readFileSync(bin, 'utf8').replace(/^#!.*\n/, '');
writeFileSync(bin, `#!/usr/bin/env node\n${body}`);
chmodSync(bin, 0o755);

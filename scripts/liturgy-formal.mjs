import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const jarDir = resolve(root, '.tmp');
const jar = resolve(jarDir, 'tla2tools.jar');
const url = 'https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar';
const sha = '936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88';

mkdirSync(jarDir, { recursive: true });
if (!existsSync(jar)) {
  const curl = spawnSync('curl', ['-fsSL', '-o', jar, url], { encoding: 'utf8' });
  if (curl.status !== 0) {
    process.stderr.write(curl.stderr ?? 'failed to download tla2tools.jar\n');
    process.exit(curl.status ?? 1);
  }
}
const digest = createHash('sha256').update(readFileSync(jar)).digest('hex');
if (digest !== sha) {
  console.error('tla2tools.jar checksum mismatch');
  process.exit(1);
}

const specs = ['WebTraps', 'ApplyLedger', 'RefreshSwap'];
for (const spec of specs) {
  const log = resolve(jarDir, `tlc-${spec}.log`);
  const run = spawnSync('java', ['-cp', jar, 'tlc2.TLC', '-workers', 'auto', '-cleanup', `${spec}.tla`], {
    cwd: resolve(root, 'spec/tla'),
    encoding: 'utf8',
  });
  const text = `${run.stdout ?? ''}${run.stderr ?? ''}`;
  writeFileSync(log, text);
  process.stdout.write(text);
  if (run.status !== 0 || !text.includes('No error has been found')) {
    console.error(`TLC failed for ${spec}`);
    process.exit(run.status ?? 1);
  }
}
console.log('formal TLC passed for WebTraps ApplyLedger RefreshSwap');

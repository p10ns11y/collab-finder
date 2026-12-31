import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const root = resolve(import.meta.dirname, '..');
const targets = ['packages/core/src/ledger.ts', 'packages/core/src/refresh.ts'];
const operators = [
  ['===', '!=='],
  ['!==', '==='],
  ['&&', '||'],
  ['||', '&&'],
];

function stripNoise(source) {
  return source
    .replace(/\/\*[\s\S]*?\*\//g, block => ' '.repeat(block.length))
    .replace(/\/\/.*$/gm, line => ' '.repeat(line.length));
}

function mutantsFor(source) {
  const masked = stripNoise(source);
  const found = [];
  for (const [from, to] of operators) {
    let index = 0;
    while (index < masked.length) {
      const at = masked.indexOf(from, index);
      if (at === -1) break;
      found.push({ from, to, at });
      index = at + from.length;
    }
  }
  return found;
}

const tempDir = mkdtempSync(join(tmpdir(), 'liturgy-mutate-'));
const tempSourceFile = join(tempDir, 'mutant.ts');

function cleanup() {
  rmSync(tempDir, { recursive: true, force: true });
}

const testFiles = [
  'tests/tdd/edges.test.ts',
  'tests/mbt/direction.test.ts',
  'tests/pbt/invariants.test.ts',
];

function runTests(envOverride) {
  const args = [
    '--experimental-strip-types',
    '--disable-warning=ExperimentalWarning',
    '--import',
    resolve(root, 'scripts/liturgy-register.mjs'),
    ...(envOverride ? ['--import', resolve(root, 'scripts/liturgy-mutate-register.mjs')] : []),
    '--test',
    ...testFiles,
  ];
  const result = spawnSync('node', args, {
    cwd: root,
    encoding: 'utf8',
    env: envOverride ? { ...process.env, ...envOverride } : process.env,
  });
  return result.status === 0;
}

function lineOf(source, index) {
  return source.slice(0, index).split('\n').length;
}

try {
  if (!runTests()) {
    console.error('baseline tests failed before mutation');
    process.exit(1);
  }

  let generated = 0;
  let killed = 0;
  const survivors = [];

  for (const relative of targets) {
    const filePath = resolve(root, relative);
    const targetUrl = pathToFileURL(filePath).href;
    const original = readFileSync(filePath, 'utf8');
    const mutants = mutantsFor(original);
    if (mutants.length === 0) {
      console.error(`no mutants generated for ${relative}`);
      process.exit(1);
    }
    let fileKilled = 0;
    let fileSurvived = 0;
    for (const mutant of mutants) {
      generated += 1;
      const next = original.slice(0, mutant.at) + mutant.to + original.slice(mutant.at + mutant.from.length);
      if (next === original) continue;
      writeFileSync(tempSourceFile, next);
      const passed = runTests({
        LITURGY_MUTATE_TARGET_URL: targetUrl,
        LITURGY_MUTATE_SOURCE_FILE: tempSourceFile,
      });
      if (passed) {
        fileSurvived += 1;
        survivors.push(`${relative}:${lineOf(original, mutant.at)} ${mutant.from}->${mutant.to}`);
      } else {
        fileKilled += 1;
        killed += 1;
      }
    }
    console.log(`mutation target ${relative} generated ${mutants.length} killed ${fileKilled} survived ${fileSurvived}`);
  }

  console.log(`mutation generated ${generated} killed ${killed} survived ${survivors.length}`);
  if (generated === 0) {
    console.error('mutation produced no mutants');
    process.exit(1);
  }
  if (survivors.length > 0) {
    console.error('surviving mutants:');
    for (const row of survivors) console.error(`  ${row}`);
    process.exit(1);
  }
} finally {
  cleanup();
}

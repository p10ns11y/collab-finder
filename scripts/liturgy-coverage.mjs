import { spawnSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { parseCoverageReport } from './liturgy-coverage-parse.mjs';

const root = resolve(import.meta.dirname, '..');
const floor = Number(process.env.LITURGY_COVERAGE_MIN ?? '70');
const watched = [
  'packages/core/src/ledger.ts',
  'packages/core/src/refresh.ts',
  'packages/core/src/match.ts',
  'packages/core/src/pool.ts',
];

const result = spawnSync(
  'node',
  [
    '--experimental-strip-types',
    '--disable-warning=ExperimentalWarning',
    '--experimental-test-coverage',
    '--import',
    resolve(root, 'scripts/liturgy-register.mjs'),
    '--test',
    'tests/tdd/edges.test.ts',
    'tests/mbt/direction.test.ts',
    'tests/pbt/invariants.test.ts',
    'packages/core/test/ledger.test.ts',
    'packages/core/test/refresh.test.ts',
    'packages/core/test/core.test.ts',
  ],
  { cwd: root, encoding: 'utf8' },
);

process.stdout.write(result.stdout ?? '');
process.stderr.write(result.stderr ?? '');
if (result.status !== 0) process.exit(result.status ?? 1);

const report = `${result.stdout ?? ''}\n${result.stderr ?? ''}`;
const rows = parseCoverageReport(report);
if (rows.length === 0) {
  console.error('coverage report missing; node --experimental-test-coverage produced no rows');
  process.exit(1);
}

const files = [];
let failed = false;
for (const target of watched) {
  const base = target.split('/').pop();
  const row = rows.find(item => item.file === target || item.file.endsWith(`/${target}`) || item.file.endsWith(target) || item.file === base);
  if (!row) {
    console.error(`coverage missing for ${target}`);
    failed = true;
    continue;
  }
  console.log(`coverage ${target} line ${row.line}% floor ${floor}%`);
  files.push({
    filename: target,
    summary: { lines: { count: 100, covered: Math.round(row.line), percent: row.line } },
  });
  if (row.line < floor) {
    console.error(`coverage ${target} ${row.line}% is below ${floor}%`);
    failed = true;
  }
}

mkdirSync(resolve(root, '.tmp'), { recursive: true });
writeFileSync(resolve(root, '.tmp/liturgy-cov.json'), `${JSON.stringify({ data: [{ files }] }, null, 2)}\n`);
if (failed) process.exit(1);

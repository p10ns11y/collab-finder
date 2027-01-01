import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { checkLiturgy } from '../scripts/liturgy-check.ts';
import { buildDirectionGraphExport } from '../scripts/liturgy-export-graph.ts';

const root = fileURLToPath(new URL('../../..', import.meta.url));

test('direction graph matches the intended workflow', () => {
  const directionIntent = JSON.parse(readFileSync(new URL('../../../docs/liturgy/direction-intent.json', import.meta.url), 'utf8'));
  const directionSnap = JSON.parse(readFileSync(new URL('../../../docs/liturgy/direction-graph.snapshot.json', import.meta.url), 'utf8'));
  assert.deepEqual(checkLiturgy(directionIntent, buildDirectionGraphExport(), directionSnap), []);
});

test('liturgy check fails when a transition is dropped from the live graph', () => {
  const directionIntent = JSON.parse(readFileSync(new URL('../../../docs/liturgy/direction-intent.json', import.meta.url), 'utf8'));
  const graph = buildDirectionGraphExport();
  graph.transitions = graph.transitions.slice(1);
  const findings = checkLiturgy(directionIntent, graph, null);
  assert.ok(findings.some(item => item.startsWith('missing-transition')));
});

test('pnpm liturgy exits 0 on the current machines', () => {
  const run = spawnSync('bash', ['scripts/liturgy-guard-liturgy.sh'], { cwd: root, encoding: 'utf8' });
  assert.equal(run.status, 0, run.stderr || run.stdout);
});

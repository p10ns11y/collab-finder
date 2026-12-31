import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { checkLiturgy } from '../scripts/liturgy-check.ts';
import { buildDirectionGraphExport, buildFlowGraphExport, buildResultsGraphExport } from '../scripts/liturgy-export-graph.ts';

const root = fileURLToPath(new URL('../../..', import.meta.url));

test('flow, results and direction graphs match the intended workflow', () => {
  const flowIntent = JSON.parse(readFileSync(new URL('../../../docs/liturgy/flow-intent.json', import.meta.url), 'utf8'));
  const resultsIntent = JSON.parse(readFileSync(new URL('../../../docs/liturgy/results-intent.json', import.meta.url), 'utf8'));
  const directionIntent = JSON.parse(readFileSync(new URL('../../../docs/liturgy/direction-intent.json', import.meta.url), 'utf8'));
  const flowSnap = JSON.parse(readFileSync(new URL('../../../docs/liturgy/flow-graph.snapshot.json', import.meta.url), 'utf8'));
  const resultsSnap = JSON.parse(readFileSync(new URL('../../../docs/liturgy/results-graph.snapshot.json', import.meta.url), 'utf8'));
  const directionSnap = JSON.parse(readFileSync(new URL('../../../docs/liturgy/direction-graph.snapshot.json', import.meta.url), 'utf8'));
  assert.deepEqual(checkLiturgy(flowIntent, buildFlowGraphExport(), flowSnap), []);
  assert.deepEqual(checkLiturgy(resultsIntent, buildResultsGraphExport(), resultsSnap), []);
  assert.deepEqual(checkLiturgy(directionIntent, buildDirectionGraphExport(), directionSnap), []);
});

test('liturgy check fails when a transition is dropped from the live graph', () => {
  const flowIntent = JSON.parse(readFileSync(new URL('../../../docs/liturgy/flow-intent.json', import.meta.url), 'utf8'));
  const graph = buildFlowGraphExport();
  graph.transitions = graph.transitions.slice(1);
  const findings = checkLiturgy(flowIntent, graph, null);
  assert.ok(findings.some(item => item.startsWith('missing-transition')));
});

test('pnpm liturgy exits 0 on the current machines', () => {
  const run = spawnSync('bash', ['scripts/liturgy-guard-liturgy.sh'], { cwd: root, encoding: 'utf8' });
  assert.equal(run.status, 0, run.stderr || run.stdout);
});

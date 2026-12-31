import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createActor } from 'xstate';
import { directionMachine, stateKeyOf } from '../src/direction-machine.ts';
import { next, START } from '../src/flow.ts';
import { buildDirectionGraphExport, buildFlowGraphExport, buildResultsGraphExport, serializeGraphExport, type GraphExport } from './liturgy-export-graph.ts';

type Intent = {
  id: string;
  initial: string;
  states: string[];
  events: string[];
  reachable: string[];
  terminal: string[];
  transitions: Array<{ from: string; event: string; to: string }>;
};

const root = resolve(fileURLToPath(new URL('.', import.meta.url)), '../../..');

const clone = <T>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

const edgeKey = (edge: { from: string; event: string; to: string }) => `${edge.from}|${edge.event}|${edge.to}`;

const sameList = (a: ReadonlyArray<string>, b: ReadonlyArray<string>) =>
  a.length === b.length && a.every((item, i) => item === b[i]);

export function checkLiturgy(intent: Intent, graph: GraphExport, snapshot: GraphExport | null): string[] {
  const findings = new Set<string>();
  if (graph.id !== intent.id) findings.add(`id-mismatch ${graph.id}`);
  if (graph.initial !== intent.initial) findings.add(`initial-mismatch ${graph.initial}`);

  const intentStates = [...intent.states].sort((a, b) => a.localeCompare(b));
  const graphStates = [...graph.states].sort((a, b) => a.localeCompare(b));
  for (const state of intentStates) if (!graphStates.includes(state)) findings.add(`missing-state ${state}`);
  for (const state of graphStates) if (!intentStates.includes(state)) findings.add(`extra-state ${state}`);

  const intentEvents = [...intent.events].sort((a, b) => a.localeCompare(b));
  const graphEvents = [...graph.events].sort((a, b) => a.localeCompare(b));
  for (const event of intentEvents) if (!graphEvents.includes(event)) findings.add(`missing-event ${event}`);
  for (const event of graphEvents) if (!intentEvents.includes(event)) findings.add(`extra-event ${event}`);

  const intentReachable = [...intent.reachable].sort((a, b) => a.localeCompare(b));
  const graphReachable = [...graph.reachable].sort((a, b) => a.localeCompare(b));
  if (!sameList(intentReachable, graphReachable)) findings.add(`reachable-mismatch ${graphReachable.join(',')}`);
  for (const state of graph.states) if (!graph.reachable.includes(state)) findings.add(`unreachable-state ${state}`);

  const intentTerminal = [...intent.terminal].sort((a, b) => a.localeCompare(b));
  const graphTerminal = [...graph.terminal].sort((a, b) => a.localeCompare(b));
  if (!sameList(intentTerminal, graphTerminal)) findings.add(`terminal-mismatch ${graphTerminal.join(',')}`);

  const intentEdges = new Set(intent.transitions.map(edgeKey));
  const graphEdges = new Set(graph.transitions.map(edgeKey));
  const intentByPair = new Map<string, Array<{ from: string; event: string; to: string }>>();
  for (const edge of intent.transitions) {
    const key = `${edge.from}|${edge.event}`;
    intentByPair.set(key, [...(intentByPair.get(key) ?? []), edge]);
  }
  for (const edge of intent.transitions) {
    if (!graphEdges.has(edgeKey(edge))) findings.add(`missing-transition ${edge.from} ${edge.event} ${edge.to}`);
  }
  for (const edge of graph.transitions) {
    if (intentEdges.has(edgeKey(edge))) continue;
    const expected = intentByPair.get(`${edge.from}|${edge.event}`);
    if (expected && expected.length > 0) findings.add(`wrong-target ${edge.from} ${edge.event} ${edge.to}`);
    else findings.add(`extra-transition ${edge.from} ${edge.event} ${edge.to}`);
  }

  if (snapshot) {
    if (serializeGraphExport(snapshot) !== serializeGraphExport(graph)) findings.add('snapshot-drift');
  }
  return [...findings].sort((a, b) => a.localeCompare(b));
}

function checkFlowInvariants(): string[] {
  const findings: string[] = [];
  if (START.step !== 'loading') findings.push('invariant-violation INV-FLOW-001 start');
  const loaded = next(START, { type: 'POOL_LOADED' });
  if (!loaded || loaded.step !== 'find') findings.push('invariant-violation INV-FLOW-001 pool');
  if (loaded && next(loaded, { type: 'CONFIRM' }) !== null) findings.push('invariant-violation INV-FLOW-001 confirm-from-find');
  return findings;
}

function checkDirectionRuntimeInvariants(): string[] {
  const findings: string[] = [];
  const actor = createActor(directionMachine).start();
  if (stateKeyOf(actor.getSnapshot().value) !== 'ask') findings.push('invariant-violation INV-DIR-001 start');
  actor.send({ type: 'DESCRIBE', text: 'Senior backend engineer, Go and Postgres' });
  actor.send({ type: 'POINTED', destinations: 1, marketUsable: true, moves: [{ id: 'r1', kind: 'listing', title: 'Role', source: 'pool', postedAt: '2026-11-10', checkedAt: '2026-11-19', reason: 'Fit', organisation: 'Org', url: 'https://example.com' }] });
  actor.send({ type: 'PICK', id: 'r1', kind: 'listing' });
  actor.send({ type: 'SCREEN_PASS' });
  actor.send({ type: 'PREPARE' });
  actor.send({ type: 'RESEARCHED', unchecked: [] });
  actor.send({ type: 'DRAFTED' });
  actor.send({ type: 'HE_REVIEWS' });
  actor.send({ type: 'HE_APPROVES' });
  if (stateKeyOf(actor.getSnapshot().value) !== 'approved') findings.push('invariant-violation INV-DIR-002 approved');
  actor.send({ type: 'HE_MOVED', record: 'productAuto' as never });
  if (stateKeyOf(actor.getSnapshot().value) !== 'approved') findings.push('invariant-violation INV-DIR-002 refused-auto-move');
  actor.send({ type: 'HE_CHANGES' });
  if (actor.getSnapshot().context.approvedVersion !== null) findings.push('invariant-violation INV-DIR-003 edit-clears-approval');
  actor.stop();
  return findings;
}

function seededFaults(intent: Intent, graph: GraphExport, snapshot: GraphExport) {
  return [
    {
      name: 'drop-transition',
      expectPrefix: 'missing-transition',
      run: () => {
        const drifted = clone(graph);
        drifted.transitions = drifted.transitions.slice(1);
        return checkLiturgy(intent, drifted, null);
      },
    },
    {
      name: 'extra-state',
      expectPrefix: 'extra-state',
      run: () => {
        const drifted = clone(graph);
        drifted.states = [...drifted.states, 'orphan'].sort((a, b) => a.localeCompare(b));
        drifted.reachable = [...drifted.reachable];
        return checkLiturgy(intent, drifted, null);
      },
    },
    {
      name: 'wrong-target',
      expectPrefix: 'wrong-target',
      run: () => {
        const drifted = clone(graph);
        const first = drifted.transitions[0];
        if (first) first.to = drifted.states.find(state => state !== first.to) ?? first.to;
        return checkLiturgy(intent, drifted, null);
      },
    },
    {
      name: 'unreachable-state',
      expectPrefix: 'unreachable-state',
      run: () => {
        const drifted = clone(graph);
        drifted.states = [...drifted.states, 'orphan'].sort((a, b) => a.localeCompare(b));
        return checkLiturgy(intent, drifted, null);
      },
    },
    {
      name: 'terminal-mismatch',
      expectPrefix: 'terminal-mismatch',
      run: () => {
        const drifted = clone(graph);
        drifted.terminal = ['confirmed'];
        return checkLiturgy(intent, drifted, null);
      },
    },
    {
      name: 'snapshot-drift',
      expectPrefix: 'snapshot-drift',
      run: () => {
        const drifted = clone(snapshot);
        drifted.transitions = drifted.transitions.slice(1);
        return checkLiturgy(intent, graph, drifted);
      },
    },
  ];
}

function checkDirectionInvariants(graph: GraphExport): string[] {
  const findings: string[] = [...checkDirectionRuntimeInvariants()];
  if (graph.states.includes('hidden')) findings.push('invariant-violation INV-DIRECTION-001 hidden');
  for (const edge of graph.transitions) {
    if (edge.to === 'approved' && edge.event !== 'HE_APPROVES') findings.push(`invariant-violation INV-DIRECTION-002 ${edge.from} ${edge.event}`);
    if (edge.to === 'moved' && edge.event !== 'HE_MOVED') findings.push(`invariant-violation INV-DIRECTION-002 ${edge.from} ${edge.event}`);
  }
  for (const kind of ['listing', 'project', 'collaboration', 'study', 'person', 'skill']) {
    if (!graph.reachable.includes(`destinationOpen.${kind}`)) findings.push(`invariant-violation INV-DIRECTION-003 ${kind}`);
  }
  return findings;
}

function graphOf(name: 'flow' | 'results' | 'direction'): GraphExport {
  switch (name) {
    case 'flow': return buildFlowGraphExport();
    case 'results': return buildResultsGraphExport();
    case 'direction': return buildDirectionGraphExport();
    default: {
      const exhaustive: never = name;
      return exhaustive;
    }
  }
}

function runOne(name: 'flow' | 'results' | 'direction') {
  const intent = JSON.parse(readFileSync(resolve(root, `docs/liturgy/${name}-intent.json`), 'utf8')) as Intent;
  const snapshot = JSON.parse(readFileSync(resolve(root, `docs/liturgy/${name}-graph.snapshot.json`), 'utf8')) as GraphExport;
  const graphA = graphOf(name);
  const graphB = graphOf(name);
  const findings = [
    ...checkLiturgy(intent, graphA, snapshot),
    ...(name === 'flow' ? checkFlowInvariants() : []),
    ...(name === 'direction' ? checkDirectionInvariants(graphA) : []),
  ];
  const deterministic = serializeGraphExport(graphA) === serializeGraphExport(graphB);
  const faults = seededFaults(intent, graphA, snapshot).map(fault => {
    const hits = fault.run();
    return { name: fault.name, expectPrefix: fault.expectPrefix, caught: hits.some(item => item.startsWith(fault.expectPrefix)), hits };
  });
  return { name, graph: graphA, findings, deterministic, faults };
}

const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  const reports = [runOne('flow'), runOne('results'), runOne('direction')];
  const failed: string[] = [];
  for (const report of reports) {
    console.log(`liturgy oracle=${report.graph.id} states=${report.graph.states.length} transitions=${report.graph.transitions.length} findings=${report.findings.length} deterministic=${report.deterministic}`);
    for (const fault of report.faults) {
      console.log(`liturgy fault ${report.name} ${fault.name} caught=${fault.caught} expect=${fault.expectPrefix}`);
    }
    if (report.findings.length > 0) failed.push(`${report.name} findings: ${report.findings.join('; ')}`);
    if (!report.deterministic) failed.push(`${report.name} determinism check failed`);
    for (const fault of report.faults) {
      if (!fault.caught) failed.push(`${report.name} seeded fault '${fault.name}' was not caught`);
    }
  }
  if (failed.length > 0) {
    for (const line of failed) console.error(line);
    process.exit(1);
  }
  console.log('liturgy passed');
}

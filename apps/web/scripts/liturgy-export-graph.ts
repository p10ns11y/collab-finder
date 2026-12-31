import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { getShortestPaths } from '@xstate/graph';
import { transition, type AnyStateMachine } from 'xstate';
import { flowMachine, type EventType, type FlowEvent } from '../src/flow.ts';
import { resultsMachine, type ResultsEvent } from '../src/results-machine.ts';

export type GraphEdge = { from: string; event: string; to: string };
export type GraphExport = {
  schema_version: 'graph-export.v1';
  id: string;
  initial: string;
  states: string[];
  events: string[];
  reachable: string[];
  terminal: string[];
  transitions: GraphEdge[];
};

const FLOW_EVENTS: ReadonlyArray<EventType> = ['POOL_LOADED', 'POOL_FAILED', 'RETRY', 'EDIT', 'MATCHED', 'MATCH_FAILED', 'TAILOR', 'PACK', 'REQUEST_CONFIRM', 'CONFIRM', 'CANCEL', 'CONFIRM_FAILED'];
const RESULTS_EVENTS: ReadonlyArray<ResultsEvent['type']> = ['ASK', 'MATCHED', 'OPEN_ROLE', 'CLOSE', 'OPEN_FILTERS', 'SHOW_MORE', 'EDIT'];

const flowProbe = (type: EventType): FlowEvent => {
  switch (type) {
    case 'MATCHED': return { type, view: { kind: 'results', result: {} as never, ms: 0 } };
    case 'MATCH_FAILED': return { type, view: { kind: 'outOfScope', reason: 'probe' } };
    case 'TAILOR': return { type, outline: {} as never };
    case 'PACK': return { type, pack: {} as never };
    case 'REQUEST_CONFIRM': return { type, ask: { id: 0, title: '', body: '', pack: {} as never } };
    default: return { type } as FlowEvent;
  }
};

const resultsProbe = (type: ResultsEvent['type']): ResultsEvent => {
  switch (type) {
    case 'OPEN_ROLE': return { type, id: 'r1' };
    default: return { type } as ResultsEvent;
  }
};

const sortEdges = (edges: GraphEdge[]): GraphEdge[] =>
  [...edges].sort((a, b) => a.from.localeCompare(b.from) || a.event.localeCompare(b.event) || a.to.localeCompare(b.to));

const reachableOf = (initial: string, edges: ReadonlyArray<GraphEdge>): string[] => {
  const seen = new Set([initial]);
  const queue = [initial];
  while (queue.length > 0) {
    const current = queue.shift()!;
    for (const edge of edges) {
      if (edge.from !== current || seen.has(edge.to)) continue;
      seen.add(edge.to);
      queue.push(edge.to);
    }
  }
  return [...seen].sort((a, b) => a.localeCompare(b));
};

export function buildGraphExport(id: string, machine: AnyStateMachine, probes: ReadonlyArray<{ type: string }>): GraphExport {
  const paths = getShortestPaths(machine, { events: probes as never, serializeState: s => String(s.value) });
  const initial = String(machine.config.initial);
  const declared = Object.keys(machine.config.states ?? {}).sort((a, b) => a.localeCompare(b));
  const transitions = sortEdges(paths.flatMap(path => probes.flatMap(probe => {
    if (!path.state.can(probe as never)) return [];
    return [{ from: String(path.state.value), event: probe.type, to: String(transition(machine, path.state, probe as never)[0].value) }];
  })));
  const reachable = reachableOf(initial, transitions);
  const outgoing = new Set(transitions.map(edge => edge.from));
  const terminal = declared.filter(state => !outgoing.has(state)).sort((a, b) => a.localeCompare(b));
  const events = [...new Set(transitions.map(edge => edge.event))].sort((a, b) => a.localeCompare(b));
  return {
    schema_version: 'graph-export.v1',
    id,
    initial,
    states: declared,
    events,
    reachable,
    terminal,
    transitions,
  };
}

export const buildFlowGraphExport = (): GraphExport =>
  buildGraphExport('flowMachine', flowMachine, FLOW_EVENTS.map(flowProbe));

export const buildResultsGraphExport = (): GraphExport =>
  buildGraphExport('resultsMachine', resultsMachine, RESULTS_EVENTS.map(resultsProbe));

export const serializeGraphExport = (graph: GraphExport): string => `${JSON.stringify(graph, null, 2)}\n`;

const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  const args = process.argv.slice(2);
  const which = args[0] === 'results' ? 'results' : 'flow';
  const graph = which === 'results' ? buildResultsGraphExport() : buildFlowGraphExport();
  const body = serializeGraphExport(graph);
  const outIdx = args.indexOf('--out');
  if (outIdx !== -1) {
    const target = args[outIdx + 1];
    if (!target) {
      console.error('usage: liturgy-export-graph.ts [flow|results] --out <path>');
      process.exit(2);
    }
    writeFileSync(resolve(target), body, 'utf8');
    console.log(`wrote ${target} (${graph.states.length} states, ${graph.transitions.length} transitions)`);
    process.exit(0);
  }
  process.stdout.write(body);
}

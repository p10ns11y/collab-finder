import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { getShortestPaths } from '@xstate/graph';
import { transition, type AnyStateMachine } from 'xstate';
import {
  DESTINATION_KINDS,
  directionMachine,
  stateKeyOf,
  type DestinationKind,
  type DirectionEvent,
  type Move,
} from '../src/direction-machine.ts';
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

const PROBE_MOVES: ReadonlyArray<Move> = [
  { id: 'm-listing', kind: 'listing', title: 'Role', source: 'pool', postedAt: '2026-11-10', checkedAt: '2026-11-19', reason: 'Fit', organisation: 'Org', url: 'https://example.com' },
];

const directionProbes = (): ReadonlyArray<DirectionEvent> => [
  { type: 'DESCRIBE', text: 'Senior backend engineer, Go and Postgres' },
  { type: 'POINTED', destinations: 1, marketUsable: true, moves: PROBE_MOVES },
  { type: 'POINTED', destinations: 0, marketUsable: false, moves: [] },
  ...DESTINATION_KINDS.map((kind: DestinationKind): DirectionEvent => ({ type: 'PICK', id: `m-${kind}`, kind })),
  { type: 'SHOW_TYPE', kind: 'listing' },
  { type: 'SHOW_TYPE', kind: 'project' },
  { type: 'SHOW_TYPE', kind: 'all' },
  { type: 'SCREEN_PASS' },
  { type: 'SCREEN_HIDE', reason: 'stale' },
  { type: 'SCREEN_FLAG', reason: 'unknown' },
  { type: 'HE_KEEPS' },
  { type: 'HE_DROPS' },
  { type: 'PREPARE' },
  { type: 'RESEARCHED', unchecked: ['Company facts not checked'] },
  { type: 'DRAFTED' },
  { type: 'HE_EDITS' },
  { type: 'HE_REVIEWS' },
  { type: 'HE_APPROVES' },
  { type: 'HE_CHANGES' },
  { type: 'HE_SKIPS' },
  { type: 'HE_MOVED', record: 'personWord' },
  { type: 'CONFIRMATION_SEEN' },
  { type: 'NO_CONFIRMATION' },
  { type: 'HE_CONFIRMS' },
  { type: 'DECLINE_SEEN' },
  { type: 'NEXT_STAGE_SEEN' },
  { type: 'NO_REPLY' },
  { type: 'FEEDBACK_RECORDED' },
  { type: 'BACK' },
  { type: 'EDIT' },
];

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

const sortEdges = (edges: GraphEdge[]): GraphEdge[] => {
  const seen = new Set<string>();
  const unique: GraphEdge[] = [];
  for (const e of edges) {
    const k = `${e.from}|${e.event}|${e.to}`;
    if (seen.has(k)) continue;
    seen.add(k);
    unique.push(e);
  }
  return unique.sort((a, b) => a.from.localeCompare(b.from) || a.event.localeCompare(b.event) || a.to.localeCompare(b.to));
};

const declaredAtomicStates = (states: Record<string, { states?: Record<string, unknown> }> | undefined, prefix = ''): string[] => {
  if (!states) return [];
  const out: string[] = [];
  for (const [name, node] of Object.entries(states)) {
    const full = prefix ? `${prefix}.${name}` : name;
    if (node && typeof node === 'object' && node.states && Object.keys(node.states).length > 0) {
      out.push(...declaredAtomicStates(node.states as Record<string, { states?: Record<string, unknown> }>, full));
    } else {
      out.push(full);
    }
  }
  return out.sort((a, b) => a.localeCompare(b));
};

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

export function buildGraphExport(
  id: string,
  machine: AnyStateMachine,
  probes: ReadonlyArray<{ type: string }>,
  serializePathState?: (state: { value: unknown; context: unknown }) => string,
): GraphExport {
  const paths = getShortestPaths(machine, {
    events: probes as never,
    serializeState: ((s: { value: unknown; context: unknown }) => (serializePathState ? serializePathState(s) : stateKeyOf(s.value))) as never,
  });
  const initial = String(machine.config.initial);
  const declared = declaredAtomicStates(machine.config.states as Record<string, { states?: Record<string, unknown> }>);
  const transitions = sortEdges(paths.flatMap(path => probes.flatMap(probe => {
    if (!path.state.can(probe as never)) return [];
    const from = stateKeyOf(path.state.value);
    const to = stateKeyOf(transition(machine, path.state, probe as never)[0].value);
    return [{ from, event: probe.type, to }];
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

export const buildDirectionGraphExport = (): GraphExport =>
  buildGraphExport('directionMachine', directionMachine, directionProbes(), s => {
    const key = stateKeyOf(s.value);
    const ctx = s.context as { kind?: string | null; moves?: ReadonlyArray<unknown> };
    if (key === 'screening' || key === 'flagged') return `${key}|${ctx.kind ?? ''}`;
    if (key === 'results' || key === 'alternatives') return `${key}|${(ctx.moves?.length ?? 0) > 0 ? 'has' : 'empty'}`;
    return key;
  });

export const serializeGraphExport = (graph: GraphExport): string => `${JSON.stringify(graph, null, 2)}\n`;

const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  const args = process.argv.slice(2);
  const which = args[0] === 'results' ? 'results' : args[0] === 'direction' ? 'direction' : 'flow';
  const graph = which === 'results' ? buildResultsGraphExport() : which === 'direction' ? buildDirectionGraphExport() : buildFlowGraphExport();
  const body = serializeGraphExport(graph);
  const outIdx = args.indexOf('--out');
  if (outIdx !== -1) {
    const target = args[outIdx + 1];
    if (!target) {
      console.error('usage: liturgy-export-graph.ts [flow|results|direction] --out <path>');
      process.exit(2);
    }
    writeFileSync(resolve(target), body, 'utf8');
    console.log(`wrote ${target} (${graph.states.length} states, ${graph.transitions.length} transitions)`);
    process.exit(0);
  }
  process.stdout.write(body);
}

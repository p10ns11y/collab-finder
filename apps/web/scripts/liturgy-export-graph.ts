import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { getShortestPaths } from '@xstate/graph';
import { transition, type AnyStateMachine } from 'xstate';
import { flowMachine, type EventType, type FlowEvent } from '../src/flow.ts';
import { resultsMachine, type ResultsEvent } from '../src/results-machine.ts';
import { DESTINATION_KINDS, directionMachine, serializeDirectionState, type DirectionEvent, type Move } from '../src/direction-machine.ts';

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

const sortEdges = (edges: GraphEdge[]): GraphEdge[] => {
  const seen = new Set<string>();
  const unique: GraphEdge[] = [];
  for (const edge of edges) {
    const key = `${edge.from}|${edge.event}|${edge.to}`;
    if (seen.has(key)) continue;
    seen.add(key);
    unique.push(edge);
  }
  return unique.sort((a, b) => a.from.localeCompare(b.from) || a.event.localeCompare(b.event) || a.to.localeCompare(b.to));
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

const SAMPLE_DIRECTION_MOVES: ReadonlyArray<Move> = [
  { id: 'l1', kind: 'listing', title: 'Backend Engineer', organisation: 'Acme', url: 'https://example.com/1', source: 'pool', postedAt: '2026-11-10', checkedAt: '2026-11-19', reason: 'Fits Go' },
  { id: 'p1', kind: 'project', title: 'Storage Engine', organisation: 'OpenDB', url: 'https://example.com/2', source: 'bundled', postedAt: '2026-11-12', checkedAt: '2026-11-19', reason: 'Builds systems work' },
  { id: 'c1', kind: 'collaboration', title: 'RFC Working Group', organisation: 'Systems Guild', url: 'https://example.com/3', source: 'bundled', postedAt: '2026-11-11', checkedAt: '2026-11-19', reason: 'Shared architecture' },
  { id: 's1', kind: 'study', title: 'Distributed Storage', provider: 'Open Course', url: 'https://example.com/4', source: 'bundled', postedAt: '2026-11-01', checkedAt: '2026-11-19', reason: 'Closes storage gap' },
  { id: 'u1', kind: 'person', title: 'Platform Maintainer', publicProfileUrl: 'https://example.com/5', source: 'bundled', postedAt: '2026-11-05', checkedAt: '2026-11-19', reason: 'Active maintainer' },
];

const DIRECTION_PROBES: ReadonlyArray<DirectionEvent> = [
  { type: 'DESCRIBE', text: 'Senior backend engineer, Go and Postgres' },
  { type: 'POINTED', destinations: 5, marketUsable: true, moves: SAMPLE_DIRECTION_MOVES },
  { type: 'POINTED', destinations: 0, marketUsable: false, moves: [] },
  ...DESTINATION_KINDS.map((kind, i): DirectionEvent => ({ type: 'PICK', id: `m-${i}`, kind })),
  { type: 'SHOW_TYPE', kind: 'listing' },
  { type: 'SHOW_TYPE', kind: 'skill' },
  { type: 'EDIT' },
  { type: 'SCREEN_PASS' },
  { type: 'SCREEN_HIDE', reason: 'veto' },
  { type: 'SCREEN_FLAG', reason: 'unknown' },
  { type: 'HE_KEEPS' },
  { type: 'HE_DROPS' },
  { type: 'PREPARE' },
  { type: 'BACK' },
  { type: 'RESEARCHED', unchecked: ['finances'] },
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
];

const declaredLeafStates = (states: Record<string, { states?: Record<string, unknown> }> | undefined, prefix = ''): string[] => {
  if (!states) return [];
  const out: string[] = [];
  for (const [key, cfg] of Object.entries(states)) {
    const name = prefix ? `${prefix}.${key}` : key;
    if (cfg && cfg.states && Object.keys(cfg.states).length > 0) {
      out.push(...declaredLeafStates(cfg.states as Record<string, { states?: Record<string, unknown> }>, name));
    } else {
      out.push(name);
    }
  }
  return out.sort((a, b) => a.localeCompare(b));
};

export const buildDirectionGraphExport = (): GraphExport => {
  const paths = getShortestPaths(directionMachine, {
    events: DIRECTION_PROBES as never,
    serializeState: s => {
      const base = serializeDirectionState(s.value);
      if (base === 'screening' || base === 'flagged') return `${base}:${s.context.kind ?? 'none'}`;
      if (base === 'results' || base === 'alternatives') return `${base}:${s.context.moves.length > 0 ? 'has' : 'empty'}`;
      return base;
    },
  });
  const initial = String(directionMachine.config.initial);
  const declared = declaredLeafStates(directionMachine.config.states as Record<string, { states?: Record<string, unknown> }>);
  const transitions = sortEdges(paths.flatMap(path => DIRECTION_PROBES.flatMap(probe => {
    if (!path.state.can(probe as never)) return [];
    const nextState = transition(directionMachine, path.state, probe as never)[0];
    return [{
      from: serializeDirectionState(path.state.value),
      event: probe.type,
      to: serializeDirectionState(nextState.value),
    }];
  })));
  const reachable = reachableOf(initial, transitions);
  const outgoing = new Set(transitions.map(edge => edge.from));
  const terminal = declared.filter(state => !outgoing.has(state)).sort((a, b) => a.localeCompare(b));
  const events = [...new Set(transitions.map(edge => edge.event))].sort((a, b) => a.localeCompare(b));
  return {
    schema_version: 'graph-export.v1',
    id: 'directionMachine',
    initial,
    states: declared,
    events,
    reachable,
    terminal,
    transitions,
  };
};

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
      console.error('usage: liturgy-export-graph.ts [flow|results] --out <path>');
      process.exit(2);
    }
    writeFileSync(resolve(target), body, 'utf8');
    console.log(`wrote ${target} (${graph.states.length} states, ${graph.transitions.length} transitions)`);
    process.exit(0);
  }
  process.stdout.write(body);
}

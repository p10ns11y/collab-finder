import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { getShortestPaths } from '@xstate/graph';
import { transition, type AnyStateMachine } from 'xstate';
import {
  DESTINATION_KINDS,
  directionMachine,
  type DestinationKind,
  type DirectionEvent,
  type DirectionEventType,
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

const moveOf = (kind: DestinationKind): Move => {
  const base = {
    id: `${kind}-1`,
    title: `${kind} move`,
    source: 'bundled',
    postedAt: '2026-11-22',
    checkedAt: '2026-12-31',
    reason: 'Moves the stated direction forward.',
  };
  switch (kind) {
    case 'listing': return { ...base, kind, organisation: 'Northwind', url: 'https://jobs.example.com/1' };
    case 'project': return { ...base, kind, organisation: 'Open storage', url: 'https://projects.example.com/1' };
    case 'collaboration': return { ...base, kind, organisation: null, url: null };
    case 'study': return { ...base, kind, provider: 'Open course', url: 'https://study.example.com/1' };
    case 'person': return { ...base, kind, publicProfileUrl: 'https://people.example.com/1' };
    case 'skill': return { ...base, kind, resources: ['distributed storage notes'] };
    default: {
      const exhaustive: never = kind;
      return exhaustive;
    }
  }
};

const ALL_MOVES: ReadonlyArray<Move> = DESTINATION_KINDS.map(moveOf);

const directionProbe = (type: DirectionEventType, kind: DestinationKind = 'listing'): DirectionEvent => {
  switch (type) {
    case 'DESCRIBE': return { type, text: 'backend systems' };
    case 'POINTED': return { type, destinations: ALL_MOVES.length, marketUsable: true, moves: ALL_MOVES };
    case 'PICK': return { type, id: `${kind}-1`, kind };
    case 'SCREEN_HIDE': return { type, reason: 'cannot lawfully work' };
    case 'SCREEN_FLAG': return { type, reason: 'legality unknown' };
    case 'RESEARCHED': return { type, unchecked: ['company facts'] };
    case 'HE_MOVED': return { type, record: 'personWord' };
    case 'SHOW_TYPE': return { type, kind };
    case 'SCREEN_PASS':
    case 'HE_KEEPS':
    case 'HE_DROPS':
    case 'PREPARE':
    case 'DRAFTED':
    case 'HE_EDITS':
    case 'HE_REVIEWS':
    case 'HE_APPROVES':
    case 'HE_CHANGES':
    case 'HE_SKIPS':
    case 'CONFIRMATION_SEEN':
    case 'NO_CONFIRMATION':
    case 'HE_CONFIRMS':
    case 'DECLINE_SEEN':
    case 'NEXT_STAGE_SEEN':
    case 'NO_REPLY':
    case 'FEEDBACK_RECORDED':
    case 'BACK':
    case 'EDIT':
      return { type };
    default: {
      const exhaustive: never = type;
      return exhaustive;
    }
  }
};

const DIRECTION_EVENT_TYPES: ReadonlyArray<DirectionEventType> = [
  'DESCRIBE', 'POINTED', 'PICK', 'SCREEN_PASS', 'SCREEN_HIDE', 'SCREEN_FLAG', 'HE_KEEPS', 'HE_DROPS',
  'PREPARE', 'RESEARCHED', 'DRAFTED', 'HE_EDITS', 'HE_REVIEWS', 'HE_APPROVES', 'HE_CHANGES', 'HE_SKIPS',
  'HE_MOVED', 'CONFIRMATION_SEEN', 'NO_CONFIRMATION', 'HE_CONFIRMS', 'DECLINE_SEEN', 'NEXT_STAGE_SEEN',
  'NO_REPLY', 'FEEDBACK_RECORDED', 'BACK', 'SHOW_TYPE', 'EDIT',
];

const DIRECTION_PROBES: ReadonlyArray<DirectionEvent> = [
  ...DIRECTION_EVENT_TYPES.flatMap(type =>
    type === 'PICK' || type === 'SHOW_TYPE'
      ? DESTINATION_KINDS.map(kind => directionProbe(type, kind))
      : [directionProbe(type)],
  ),
  { type: 'SHOW_TYPE', kind: 'all' },
  { type: 'POINTED', destinations: 0, marketUsable: false, moves: [moveOf('skill'), moveOf('study')] },
  { type: 'POINTED', destinations: 1, marketUsable: true, moves: [moveOf('listing')] },
];

export const serializeStateValue = (value: unknown): string => {
  if (typeof value === 'string') return value;
  if (value && typeof value === 'object') {
    const entries = Object.entries(value as Record<string, unknown>);
    if (entries.length === 1) {
      const [name, child] = entries[0]!;
      return `${name}.${serializeStateValue(child)}`;
    }
  }
  return String(value);
};

type StateNode = { states?: Record<string, StateNode> };

const collectStates = (states: Record<string, StateNode> | undefined, prefix = ''): string[] => {
  if (!states) return [];
  return Object.entries(states).flatMap(([name, node]) => {
    const path = prefix ? `${prefix}.${name}` : name;
    const kids = node.states;
    if (kids && Object.keys(kids).length > 0) return collectStates(kids, path);
    return [path];
  }).sort((a, b) => a.localeCompare(b));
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
  const paths = getShortestPaths(machine, {
    events: probes as never,
    serializeState: s => {
      const ctx = s.context as { kind?: string | null; shown?: string; moves?: ReadonlyArray<{ kind: string }> };
      const kinds = [...new Set((ctx.moves ?? []).map(move => move.kind))].sort((a, b) => a.localeCompare(b)).join(',');
      return `${serializeStateValue(s.value)}|${ctx.kind ?? ''}|${ctx.shown ?? ''}|${kinds}`;
    },
  });
  const initial = String(machine.config.initial);
  const declared = collectStates(machine.config.states as Record<string, StateNode> | undefined);
  const raw = paths.flatMap(path => probes.flatMap(probe => {
    if (!path.state.can(probe as never)) return [];
    return [{ from: serializeStateValue(path.state.value), event: probe.type, to: serializeStateValue(transition(machine, path.state, probe as never)[0].value) }];
  }));
  const transitions = sortEdges([...new Map(raw.map(edge => [`${edge.from}|${edge.event}|${edge.to}`, edge])).values()]);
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
  buildGraphExport('directionMachine', directionMachine, DIRECTION_PROBES);

export const serializeGraphExport = (graph: GraphExport): string => `${JSON.stringify(graph, null, 2)}\n`;

const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  const args = process.argv.slice(2);
  const which = args[0] === 'results' || args[0] === 'direction' ? args[0] : 'flow';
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

import type { DestinationKind, Move } from './direction-machine.ts';

export type ConnectorKind = 'source' | 'research' | 'calendar' | 'learning' | 'people' | 'mail' | 'tool';
export type ConnectorCapability = 'pointing' | 'screening' | 'researching' | 'pack' | 'watching';

export type ConnectorResult<T> =
  | { status: 'ok'; asOf: string; data: T }
  | { status: 'unavailable'; reason: string };

export type Connector = {
  id: string;
  label: string;
  kind: ConnectorKind;
  capabilities: ReadonlyArray<ConnectorCapability>;
  destinationKinds: ReadonlyArray<DestinationKind>;
  asOf: string;
  reads: ReadonlyArray<string>;
  writes: 'none';
  fetchMoves?: (input: { description: string; kinds?: ReadonlyArray<DestinationKind> }) => ConnectorResult<ReadonlyArray<Move>>;
  research?: (move: Move) => ConnectorResult<{ facts: ReadonlyArray<string>; unchecked: ReadonlyArray<string> }>;
};

export type ConnectorRegistry = {
  list: () => ReadonlyArray<Connector>;
  register: (connector: Connector) => void;
  unregister: (id: string) => void;
  byCapability: (cap: ConnectorCapability) => ReadonlyArray<Connector>;
  collectMoves: (description: string) => {
    moves: ReadonlyArray<Move>;
    unavailable: ReadonlyArray<{ id: string; label: string; reason: string }>;
  };
  researchMove: (move: Move) => {
    facts: ReadonlyArray<string>;
    unchecked: ReadonlyArray<string>;
    unavailable: ReadonlyArray<{ id: string; label: string; reason: string }>;
  };
};

export function createConnectorRegistry(initial: ReadonlyArray<Connector> = []): ConnectorRegistry {
  const map = new Map<string, Connector>();
  for (const c of initial) {
    if (c.writes !== 'none') throw new Error(`connector ${c.id} must declare writes: "none"`);
    map.set(c.id, c);
  }
  return {
    list: () => [...map.values()],
    register(connector) {
      if (connector.writes !== 'none') throw new Error(`connector ${connector.id} must declare writes: "none"`);
      map.set(connector.id, connector);
    },
    unregister(id) {
      map.delete(id);
    },
    byCapability(cap) {
      return [...map.values()].filter(c => c.capabilities.includes(cap));
    },
    collectMoves(description) {
      const moves: Move[] = [];
      const unavailable: Array<{ id: string; label: string; reason: string }> = [];
      for (const c of map.values()) {
        if (!c.capabilities.includes('pointing') || !c.fetchMoves) continue;
        try {
          const out = c.fetchMoves({ description });
          if (out.status === 'ok') moves.push(...out.data);
          else unavailable.push({ id: c.id, label: c.label, reason: out.reason });
        } catch (err) {
          unavailable.push({ id: c.id, label: c.label, reason: err instanceof Error ? err.message : 'unavailable' });
        }
      }
      return { moves, unavailable };
    },
    researchMove(move) {
      const sources = [...map.values()].filter(c => c.capabilities.includes('researching') && c.research);
      if (sources.length === 0) {
        return {
          facts: [],
          unchecked: ['Company facts not checked: no research source connected.'],
          unavailable: [],
        };
      }
      const facts: string[] = [];
      const unchecked: string[] = [];
      const unavailable: Array<{ id: string; label: string; reason: string }> = [];
      for (const c of sources) {
        try {
          const out = c.research!(move);
          if (out.status === 'ok') {
            facts.push(...out.data.facts);
            unchecked.push(...out.data.unchecked);
          } else {
            unavailable.push({ id: c.id, label: c.label, reason: out.reason });
            unchecked.push(`${c.label} unavailable: ${out.reason}`);
          }
        } catch (err) {
          const reason = err instanceof Error ? err.message : 'unavailable';
          unavailable.push({ id: c.id, label: c.label, reason });
          unchecked.push(`${c.label} unavailable: ${reason}`);
        }
      }
      return { facts, unchecked, unavailable };
    },
  };
}

export const defaultConnectorRegistry = createConnectorRegistry();

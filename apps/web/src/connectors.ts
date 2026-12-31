import { UNCHECKED_RESEARCH } from './connector-registry.ts';
import type { DestinationKind, Move } from './direction-machine.ts';

export type ConnectorKind = 'source' | 'research' | 'calendar' | 'learning' | 'people' | 'mail' | 'tool';
export type ConnectorCapability = 'pointing' | 'screening' | 'researching' | 'pack' | 'watching';

export type ConnectorResult<T> =
  | { ok: true; data: T; asOf: string }
  | { ok: false; unavailable: true; reason: string };

export type ConnectorResearch = {
  checked: ReadonlyArray<string>;
  unchecked: ReadonlyArray<string>;
};

export type ConnectorMoveInput = {
  description: string;
  kinds: ReadonlyArray<DestinationKind>;
};

export type Connector = {
  id: string;
  name: string;
  kind: ConnectorKind;
  capabilities: ReadonlyArray<ConnectorCapability>;
  destinationKinds: ReadonlyArray<DestinationKind>;
  asOf: string;
  reads: ReadonlyArray<string>;
  writes: 'none';
  fetchMoves?: (input: ConnectorMoveInput) => ConnectorResult<ReadonlyArray<Move>>;
  research?: (move: Move) => ConnectorResult<ConnectorResearch>;
};

export type ConnectorFailure = {
  connectorId: string;
  connectorName: string;
  reason: string;
};

export type ConnectorRegistry = {
  register: (connector: Connector) => void;
  unregister: (id: string) => void;
  list: () => ReadonlyArray<Connector>;
  forCapability: (capability: ConnectorCapability) => ReadonlyArray<Connector>;
  grantConsent: (connectorId: string) => void;
  hasConsent: (connectorId: string) => boolean;
  queryMoves: (input: ConnectorMoveInput) => { moves: ReadonlyArray<Move>; failures: ReadonlyArray<ConnectorFailure> };
  queryResearch: (move: Move) => { checked: ReadonlyArray<string>; unchecked: ReadonlyArray<string>; failures: ReadonlyArray<ConnectorFailure> };
};

const needsConsent = (c: Connector): boolean => c.reads.some(field => field !== 'public');

export function createConnectorRegistry(initial: ReadonlyArray<Connector> = []): ConnectorRegistry {
  const items = new Map<string, Connector>();
  const consented = new Set<string>();
  for (const connector of initial) {
    if (connector.writes !== 'none') continue;
    items.set(connector.id, connector);
  }
  return {
    register(connector) {
      if (connector.writes !== 'none') return;
      items.set(connector.id, connector);
    },
    unregister(id) {
      items.delete(id);
      consented.delete(id);
    },
    list() {
      return [...items.values()];
    },
    forCapability(capability) {
      return [...items.values()].filter(c => c.capabilities.includes(capability));
    },
    grantConsent(connectorId) {
      consented.add(connectorId);
    },
    hasConsent(connectorId) {
      return consented.has(connectorId);
    },
    queryMoves(input) {
      const moves: Move[] = [];
      const failures: ConnectorFailure[] = [];
      for (const c of items.values()) {
        if (!c.capabilities.includes('pointing') || !c.fetchMoves) continue;
        if (needsConsent(c) && !consented.has(c.id)) {
          failures.push({ connectorId: c.id, connectorName: c.name, reason: 'Waiting for your consent before reading personal data' });
          continue;
        }
        try {
          const res = c.fetchMoves(input);
          if (res.ok) moves.push(...res.data);
          else failures.push({ connectorId: c.id, connectorName: c.name, reason: res.reason });
        } catch {
          failures.push({ connectorId: c.id, connectorName: c.name, reason: 'Connector unavailable' });
        }
      }
      return { moves, failures };
    },
    queryResearch(move) {
      const checked: string[] = [];
      const unchecked: string[] = [];
      const failures: ConnectorFailure[] = [];
      const researchers = [...items.values()].filter(c => c.capabilities.includes('researching') && c.research);
      if (researchers.length === 0) {
        return {
          checked: [],
          unchecked: [UNCHECKED_RESEARCH, 'Finances: Unknown'],
          failures: [],
        };
      }
      for (const c of researchers) {
        try {
          const res = c.research!(move);
          if (res.ok) {
            checked.push(...res.data.checked);
            unchecked.push(...res.data.unchecked);
          } else {
            failures.push({ connectorId: c.id, connectorName: c.name, reason: res.reason });
            unchecked.push(`${c.name} unavailable: ${res.reason}`);
          }
        } catch {
          failures.push({ connectorId: c.id, connectorName: c.name, reason: 'Connector unavailable' });
          unchecked.push(`${c.name} unavailable`);
        }
      }
      return { checked, unchecked, failures };
    },
  };
}

export const defaultConnectorRegistry: ConnectorRegistry = createConnectorRegistry([]);

export function runtimeConnectors(): ReadonlyArray<Connector> {
  const host = globalThis as unknown as { __kanithanjConnectors?: ReadonlyArray<Connector> };
  const fromGlobal = Array.isArray(host.__kanithanjConnectors) ? host.__kanithanjConnectors : [];
  return [...defaultConnectorRegistry.list(), ...fromGlobal.filter(c => c && c.writes === 'none')];
}

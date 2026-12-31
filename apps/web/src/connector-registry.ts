export type ConnectorDestinationKind = 'listing' | 'project' | 'collaboration' | 'study' | 'person' | 'skill';
export type ConnectorKind = 'source' | 'research' | 'calendar' | 'learning' | 'people' | 'mail' | 'tool';
export type ConnectorTransport = 'mcp' | 'webmcp';
export type ConnectorCapability = 'pointing' | 'screening' | 'researching' | 'pack' | 'watching';
export type ConnectorAction = 'prepare' | 'submit' | 'send' | 'pay' | 'sign';

export type Connector = {
  id: string;
  kind: ConnectorKind;
  transport: ConnectorTransport;
  capabilities: ReadonlyArray<ConnectorCapability>;
  destinationKinds: ReadonlyArray<ConnectorDestinationKind>;
  asOf: string | null;
  reads: ReadonlyArray<string>;
  writes: readonly [];
};

export type ConnectorRegistry = {
  connectors: ReadonlyArray<Connector>;
};

export type ConnectorRead =
  | { status: 'skipped' }
  | { status: 'ready'; body: Readonly<Record<string, string>> }
  | { status: 'unavailable'; reason: string };

export const EMPTY_REGISTRY: ConnectorRegistry = { connectors: [] };

export const UNCHECKED_SALARY = 'Not checked: no source connected for salary';
export const UNCHECKED_SCREENING = 'Not checked: no source connected for legality';
export const UNCHECKED_RESEARCH = 'Company facts not checked: no research source connected';
export const UNCHECKED_PACK = 'Not checked: no source connected for wording help';
export const UNCHECKED_WATCHING = 'Not checked: no mail or calendar source connected';

const POINTING_SOURCE_KINDS = ['project', 'collaboration', 'person'] as const;
const POINTING_NOUN: Readonly<Record<(typeof POINTING_SOURCE_KINDS)[number], string>> = {
  project: 'projects',
  collaboration: 'collaborations',
  person: 'people',
};

const joinOr = (nouns: ReadonlyArray<string>): string => {
  if (nouns.length <= 1) return nouns[0] ?? '';
  if (nouns.length === 2) return `${nouns[0]} or ${nouns[1]}`;
  return `${nouns.slice(0, -1).join(', ')} or ${nouns[nouns.length - 1]}`;
};

export const unsourcedPointingKinds = (
  registry: ConnectorRegistry,
): ReadonlyArray<(typeof POINTING_SOURCE_KINDS)[number]> =>
  POINTING_SOURCE_KINDS.filter(kind =>
    !registry.connectors.some(connector =>
      connector.capabilities.includes('pointing') && connector.destinationKinds.includes(kind),
    ),
  );

export const pointingUncheckedLine = (registry: ConnectorRegistry): string | null => {
  const kinds = unsourcedPointingKinds(registry);
  if (kinds.length === 0) return null;
  return `Not checked: no source connected for ${joinOr(kinds.map(kind => POINTING_NOUN[kind]))}. Study paths and skills come from your own words.`;
};

export const UNCHECKED_POINTING = pointingUncheckedLine(EMPTY_REGISTRY) ?? '';

const CAPABILITY_LINES: Readonly<Record<ConnectorCapability, ReadonlyArray<string>>> = {
  pointing: [UNCHECKED_POINTING, UNCHECKED_SALARY],
  screening: [UNCHECKED_SCREENING],
  researching: [UNCHECKED_RESEARCH, UNCHECKED_SALARY],
  pack: [UNCHECKED_PACK],
  watching: [UNCHECKED_WATCHING],
};

export const createRegistry = (): ConnectorRegistry => EMPTY_REGISTRY;

export const addConnector = (registry: ConnectorRegistry, connector: Connector): ConnectorRegistry => {
  if (!Array.isArray(connector.writes) || connector.writes.length > 0) return registry;
  if (registry.connectors.some(item => item.id === connector.id)) return registry;
  return { connectors: [...registry.connectors, connector] };
};

export const removeConnector = (registry: ConnectorRegistry, id: string): ConnectorRegistry => ({
  connectors: registry.connectors.filter(item => item.id !== id),
});

export const serves = (registry: ConnectorRegistry, capability: ConnectorCapability): boolean =>
  registry.connectors.some(item => item.capabilities.includes(capability));

export const uncheckedFor = (
  capability: ConnectorCapability,
  registry: ConnectorRegistry,
): ReadonlyArray<string> => {
  if (capability === 'pointing') {
    const lines: string[] = [];
    const pointing = pointingUncheckedLine(registry);
    if (pointing) lines.push(pointing);
    if (!serves(registry, 'pointing')) lines.push(UNCHECKED_SALARY);
    return lines;
  }
  return serves(registry, capability) ? [] : CAPABILITY_LINES[capability];
};

export const mergeUnchecked = (
  fromEvent: ReadonlyArray<string>,
  fromRegistry: ReadonlyArray<string>,
): ReadonlyArray<string> => [...new Set([...fromEvent, ...fromRegistry])];

export const connectorMay = (action: ConnectorAction): boolean => action === 'prepare';

export const requestBody = (
  registry: ConnectorRegistry,
  connectorId: string,
  personInput: string,
  sendPersonInput: boolean,
): ConnectorRead => {
  const connected = registry.connectors.find(item => item.id === connectorId);
  if (!connected) return { status: 'skipped' };
  if (!sendPersonInput) return { status: 'ready', body: { connectorId } };
  return { status: 'ready', body: { connectorId, personInput } };
};

export const readConnector = (
  registry: ConnectorRegistry,
  connectorId: string,
  personInput: string,
  sendPersonInput: boolean,
  available = true,
): ConnectorRead => {
  const body = requestBody(registry, connectorId, personInput, sendPersonInput);
  if (body.status !== 'ready') return body;
  if (!available) return { status: 'unavailable', reason: 'source unavailable' };
  return body;
};

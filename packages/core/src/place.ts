import { PLACES, regionOf, WORLD_REGIONS, type WorldRegion } from './vocab.ts';

export type PlaceRegionPref = WorldRegion;

export type PlaceInput = {
  description: string;
  cities?: ReadonlyArray<string>;
  workAuthorizedIn?: ReadonlyArray<string>;
};

export type PlaceRow = {
  id: string;
  region: string | null;
  remote: 'remote' | 'hybrid' | 'onsite' | 'unknown';
  location: string | null;
};

export type PlaceKeep<T extends PlaceRow> = {
  kept: T[];
  outside: T[];
  outsideCount: number;
};

const WORLD: ReadonlySet<string> = new Set(WORLD_REGIONS);

export const regionUnknown = (region: string | null): boolean =>
  region === null || region === '' || region === 'other';

export const regionOk = (prefs: ReadonlyArray<PlaceRegionPref>, r: string | null): 'yes' | 'no' | 'unknown' => {
  if (r === 'remote-anywhere') return 'yes';
  if (r === null || r === '') return 'unknown';
  if (prefs.length === 0) return 'yes';
  if (r === 'other') return 'unknown';
  return prefs.some(pref => (pref === 'EU' ? r === 'EU' || r === 'SE' : r === pref)) ? 'yes' : 'no';
};

export const swedenFar = (prefs: ReadonlyArray<string>, region: string | null): boolean =>
  prefs.includes('SE') && region === 'remote-anywhere';

const addRegion = (out: Set<PlaceRegionPref>, value: string | null): void => {
  if (!value) return;
  const upper = value.trim().toUpperCase();
  if (WORLD.has(upper)) out.add(upper as PlaceRegionPref);
  const fromText = regionOf(value);
  if (fromText && WORLD.has(fromText)) out.add(fromText as PlaceRegionPref);
  for (const [region, re] of PLACES) {
    if (re.test(value) && WORLD.has(region)) out.add(region as PlaceRegionPref);
  }
};

export function placePrefsFrom(input: PlaceInput): ReadonlyArray<PlaceRegionPref> {
  const out = new Set<PlaceRegionPref>();
  for (const [region, re] of PLACES) {
    if (re.test(input.description) && WORLD.has(region)) out.add(region as PlaceRegionPref);
  }
  for (const city of input.cities ?? []) addRegion(out, city);
  for (const right of input.workAuthorizedIn ?? []) addRegion(out, right);
  return [...out].sort();
}

export function remoteReachable(row: PlaceRow, prefs: ReadonlyArray<PlaceRegionPref>): boolean {
  if (row.remote !== 'remote') return false;
  if (prefs.length === 0) return true;
  if (row.region === 'remote-anywhere') return true;
  if (regionUnknown(row.region)) return false;
  if (row.region === 'SE') return prefs.includes('SE') || prefs.includes('EU');
  return regionOk(prefs, row.region) === 'yes';
}

const keptInPlace = (row: PlaceRow, prefs: ReadonlyArray<PlaceRegionPref>): boolean => {
  if (prefs.length === 0) return true;
  if (row.remote === 'remote') return true;
  return regionOk(prefs, row.region) !== 'no';
};

export function keepByPlace<T extends PlaceRow>(
  rows: ReadonlyArray<T>,
  prefs: ReadonlyArray<PlaceRegionPref>,
): PlaceKeep<T> {
  const kept: T[] = [];
  const outside: T[] = [];
  for (const row of rows) {
    if (keptInPlace(row, prefs)) kept.push(row);
    else outside.push(row);
  }
  return { kept, outside, outsideCount: outside.length };
}

export function placeTier(row: PlaceRow, prefs: ReadonlyArray<PlaceRegionPref>): number {
  if (prefs.length === 0) return 0;
  const remote = row.remote === 'remote';
  if (remote) {
    if (row.region === 'SE' && (prefs.includes('SE') || prefs.includes('EU'))) return 2;
    if (swedenFar(prefs, row.region)) return 4;
    if (regionUnknown(row.region)) return 5;
    if (remoteReachable(row, prefs)) return 3;
    return 7;
  }
  const ok = regionOk(prefs, row.region);
  if (ok === 'yes') {
    if (row.region === 'SE' && (prefs.includes('SE') || prefs.includes('EU'))) return 0;
    return 1;
  }
  if (ok === 'unknown') return 5;
  return 6;
}

const rankRows = <T extends PlaceRow>(
  rows: ReadonlyArray<T>,
  prefs: ReadonlyArray<PlaceRegionPref>,
  staleOf: (row: T) => boolean,
  demoteOf: (row: T) => boolean,
): T[] =>
  rows
    .map((row, index) => ({ row, index }))
    .sort((a, b) =>
      placeTier(a.row, prefs) - placeTier(b.row, prefs)
      || Number(demoteOf(a.row)) - Number(demoteOf(b.row))
      || Number(staleOf(a.row)) - Number(staleOf(b.row))
      || a.index - b.index)
    .map(({ row }) => row);

export function orderByPlace<T extends PlaceRow>(
  rows: ReadonlyArray<T>,
  prefs: ReadonlyArray<PlaceRegionPref>,
  staleOf: (row: T) => boolean,
  demoteOf: (row: T) => boolean = () => false,
): T[] {
  if (prefs.length === 0) {
    return rankRows(rows, prefs, staleOf, demoteOf);
  }
  const split = keepByPlace(rows, prefs);
  return [...rankRows(split.kept, prefs, staleOf, demoteOf), ...rankRows(split.outside, prefs, staleOf, demoteOf)];
}

export function reachableMove(row: PlaceRow, prefs: ReadonlyArray<PlaceRegionPref>): boolean {
  if (prefs.length === 0) return true;
  if (row.remote === 'remote') return remoteReachable(row, prefs);
  return regionOk(prefs, row.region) === 'yes';
}

import type { DestinationKind, MoveRecord } from './direction-machine.ts';

export type TrackOutcome = 'moved' | 'needsCheck' | 'watching' | 'waiting' | 'declined' | 'nextStage' | 'captured';

export type TrackedMove = {
  id: string;
  kind: DestinationKind;
  title: string;
  organisation: string | null;
  url: string | null;
  outcome: TrackOutcome;
  recordedBy: MoveRecord;
  updatedAt: string;
  feedback?: string;
};

export type AboutMe = {
  cities: ReadonlyArray<string>;
  needsSponsorship: boolean;
  workAuthorizedIn: ReadonlyArray<string>;
  languages: ReadonlyArray<string>;
  workRightsAnswered: boolean;
};

export const EMPTY_ABOUT_ME: AboutMe = {
  cities: [],
  needsSponsorship: false,
  workAuthorizedIn: [],
  languages: [],
  workRightsAnswered: false,
};

const STORAGE_KEY = 'kanithanj.direction.tracking.v1';

type StoredPayload = {
  schema: 'kanithanj-direction-tracking.v1';
  optIn: true;
  records: ReadonlyArray<TrackedMove>;
  aboutMe?: AboutMe;
};

function storage(): Storage | null {
  try {
    return typeof globalThis.localStorage !== 'undefined' ? globalThis.localStorage : null;
  } catch {
    return null;
  }
}

function readRaw(): StoredPayload | null {
  const s = storage();
  if (!s) return null;
  try {
    const raw = s.getItem(STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<StoredPayload>;
    if (parsed.schema !== 'kanithanj-direction-tracking.v1' || parsed.optIn !== true || !Array.isArray(parsed.records)) return null;
    return {
      schema: 'kanithanj-direction-tracking.v1',
      optIn: true,
      records: parsed.records,
      ...(parsed.aboutMe ? { aboutMe: parsed.aboutMe } : {}),
    };
  } catch {
    return null;
  }
}

function writeRaw(payload: StoredPayload): void {
  const s = storage();
  if (!s) return;
  try {
    s.setItem(STORAGE_KEY, JSON.stringify(payload));
  } catch {
    return;
  }
}

export function isTrackingOptedIn(): boolean {
  return readRaw() !== null;
}

export function readTrackedMoves(): ReadonlyArray<TrackedMove> {
  return readRaw()?.records ?? [];
}

export function readSavedAboutMe(): AboutMe | null {
  return readRaw()?.aboutMe ?? null;
}

export function enableTracking(initial: ReadonlyArray<TrackedMove> = [], aboutMe?: AboutMe): void {
  const existing = readRaw();
  writeRaw({
    schema: 'kanithanj-direction-tracking.v1',
    optIn: true,
    records: existing ? existing.records : initial,
    ...(aboutMe ? { aboutMe } : existing?.aboutMe ? { aboutMe: existing.aboutMe } : {}),
  });
}

export function saveTrackedMove(record: TrackedMove): ReadonlyArray<TrackedMove> {
  const existing = readRaw();
  if (!existing) return [];
  const next = [...existing.records.filter(r => r.id !== record.id), record];
  writeRaw({ ...existing, records: next });
  return next;
}

export function saveAboutMeIfOptedIn(aboutMe: AboutMe): void {
  const existing = readRaw();
  if (!existing) return;
  writeRaw({ ...existing, aboutMe });
}

export function exportTrackedJson(records: ReadonlyArray<TrackedMove>): string {
  return JSON.stringify(
    {
      schema: 'kanithanj-direction-tracking.v1',
      exportedAt: new Date().toISOString(),
      records,
    },
    null,
    2,
  );
}

export function deleteTrackedRecords(): void {
  const s = storage();
  if (!s) return;
  try {
    s.removeItem(STORAGE_KEY);
  } catch {
    return;
  }
}

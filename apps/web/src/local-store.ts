import type { DestinationKind, MoveRecord } from './direction-machine.ts';

export type AboutMe = {
  cities: string[];
  needsSponsorship: boolean;
  workAuthorizedIn: string[];
  languages: string[];
};

export type TrackOutcome = 'moved' | 'needsCheck' | 'watching' | 'waiting' | 'nextStage' | 'declined' | 'captured';

export type TrackedMoveRecord = {
  id: string;
  kind: DestinationKind;
  title: string;
  organisation: string | null;
  url: string | null;
  approvedAt: string;
  movedAt: string;
  record: MoveRecord;
  outcome: TrackOutcome;
  feedback?: string;
};

export type LocalExportPayload = {
  schemaVersion: 1;
  exportedAt: string;
  savedInBrowser: boolean;
  aboutMe: AboutMe;
  records: ReadonlyArray<TrackedMoveRecord>;
};

export const OPT_IN_KEY = 'kanithanj:opt-in:v1';
export const RECORDS_KEY = 'kanithanj:records:v1';
export const ABOUT_ME_KEY = 'kanithanj:about-me:v1';

export const EMPTY_ABOUT_ME: AboutMe = {
  cities: [],
  needsSponsorship: false,
  workAuthorizedIn: [],
  languages: [],
};

const safeStorage = (): Storage | null => {
  try {
    return typeof globalThis !== 'undefined' && 'localStorage' in globalThis ? globalThis.localStorage : null;
  } catch {
    return null;
  }
};

export function isLocalSaveOptedIn(): boolean {
  const s = safeStorage();
  if (!s) return false;
  try {
    return s.getItem(OPT_IN_KEY) === '1';
  } catch {
    return false;
  }
}

export function loadLocalRecords(): TrackedMoveRecord[] {
  if (!isLocalSaveOptedIn()) return [];
  const s = safeStorage();
  if (!s) return [];
  try {
    const raw = s.getItem(RECORDS_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as TrackedMoveRecord[]) : [];
  } catch {
    return [];
  }
}

export function saveLocalRecords(records: ReadonlyArray<TrackedMoveRecord>): boolean {
  if (!isLocalSaveOptedIn()) return false;
  const s = safeStorage();
  if (!s) return false;
  try {
    s.setItem(RECORDS_KEY, JSON.stringify(records));
    return true;
  } catch {
    return false;
  }
}

export function loadLocalAboutMe(): AboutMe {
  if (!isLocalSaveOptedIn()) return { ...EMPTY_ABOUT_ME, cities: [], workAuthorizedIn: [], languages: [] };
  const s = safeStorage();
  if (!s) return { ...EMPTY_ABOUT_ME, cities: [], workAuthorizedIn: [], languages: [] };
  try {
    const raw = s.getItem(ABOUT_ME_KEY);
    if (!raw) return { ...EMPTY_ABOUT_ME, cities: [], workAuthorizedIn: [], languages: [] };
    const parsed = JSON.parse(raw) as Partial<AboutMe>;
    return {
      cities: Array.isArray(parsed.cities) ? parsed.cities.filter((x): x is string => typeof x === 'string') : [],
      needsSponsorship: parsed.needsSponsorship === true,
      workAuthorizedIn: Array.isArray(parsed.workAuthorizedIn) ? parsed.workAuthorizedIn.filter((x): x is string => typeof x === 'string') : [],
      languages: Array.isArray(parsed.languages) ? parsed.languages.filter((x): x is string => typeof x === 'string') : [],
    };
  } catch {
    return { ...EMPTY_ABOUT_ME, cities: [], workAuthorizedIn: [], languages: [] };
  }
}

export function saveLocalAboutMe(aboutMe: AboutMe): boolean {
  if (!isLocalSaveOptedIn()) return false;
  const s = safeStorage();
  if (!s) return false;
  try {
    s.setItem(ABOUT_ME_KEY, JSON.stringify(aboutMe));
    return true;
  } catch {
    return false;
  }
}

export function setLocalSaveOptIn(
  enabled: boolean,
  records: ReadonlyArray<TrackedMoveRecord>,
  aboutMe: AboutMe,
): boolean {
  const s = safeStorage();
  if (!s) return false;
  try {
    if (!enabled) {
      s.removeItem(OPT_IN_KEY);
      s.removeItem(RECORDS_KEY);
      s.removeItem(ABOUT_ME_KEY);
      return true;
    }
    s.setItem(OPT_IN_KEY, '1');
    s.setItem(RECORDS_KEY, JSON.stringify(records));
    s.setItem(ABOUT_ME_KEY, JSON.stringify(aboutMe));
    return true;
  } catch {
    return false;
  }
}

export function deleteLocalRecords(): boolean {
  const s = safeStorage();
  if (!s) return false;
  try {
    s.removeItem(OPT_IN_KEY);
    s.removeItem(RECORDS_KEY);
    s.removeItem(ABOUT_ME_KEY);
    return true;
  } catch {
    return false;
  }
}

export function buildLocalExportPayload(
  records: ReadonlyArray<TrackedMoveRecord>,
  aboutMe: AboutMe,
  savedInBrowser: boolean,
  now = new Date(),
): LocalExportPayload {
  return {
    schemaVersion: 1,
    exportedAt: now.toISOString(),
    savedInBrowser,
    aboutMe,
    records,
  };
}

export function serializeLocalExport(
  records: ReadonlyArray<TrackedMoveRecord>,
  aboutMe: AboutMe,
  savedInBrowser: boolean,
  now = new Date(),
): string {
  return `${JSON.stringify(buildLocalExportPayload(records, aboutMe, savedInBrowser, now), null, 2)}\n`;
}

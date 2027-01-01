import type { PackField } from './direction-data.ts';
import type { DestinationKind, MoveRecord } from './direction-machine.ts';
import { EMPTY_ABOUT_ME, type AboutMe } from './tracking-store.ts';

export type SavedPack = {
  kind: DestinationKind;
  approved: boolean;
  unchecked: ReadonlyArray<string>;
  record: MoveRecord | null;
  fields: ReadonlyArray<PackField>;
  approvedText: string;
};

export const packText = (fields: ReadonlyArray<PackField>) =>
  fields.map(field => `${field.id}\n${field.label}\n${field.text}`).join('\n');

export const approvedPackVerified = (pack: SavedPack | undefined) => {
  if (!pack?.approved || !Array.isArray(pack.fields) || pack.fields.length === 0) return false;
  if (typeof pack.approvedText !== 'string' || pack.approvedText.length === 0) return false;
  return pack.fields.every(field => typeof field.id === 'string' && typeof field.label === 'string' && typeof field.text === 'string')
    && pack.approvedText === packText(pack.fields);
};

export type Journey = {
  description: string;
  aboutMe: AboutMe;
  openId: string | null;
  packs: Record<string, SavedPack>;
  hintCountry: 'SE' | 'US' | null;
};

const KEY = 'kanithanj.journey';

const storage = (): Storage | null => {
  try {
    return typeof sessionStorage !== 'undefined' ? sessionStorage : null;
  } catch {
    return null;
  }
};

const parseJourney = (raw: string | null): Journey | null => {
  if (!raw) return null;
  try {
    const parsed = JSON.parse(raw) as Partial<Journey>;
    if (typeof parsed.description !== 'string' || !parsed.aboutMe || typeof parsed.packs !== 'object' || parsed.packs === null) return null;
    return {
      description: parsed.description,
      aboutMe: parsed.aboutMe,
      openId: typeof parsed.openId === 'string' ? parsed.openId : null,
      packs: parsed.packs,
      hintCountry: parsed.hintCountry === 'SE' || parsed.hintCountry === 'US' ? parsed.hintCountry : null,
    };
  } catch {
    return null;
  }
};

export const isReloadNavigation = () => {
  try {
    const entry = performance.getEntriesByType('navigation')[0] as PerformanceNavigationTiming | undefined;
    return entry?.type === 'reload';
  } catch {
    return false;
  }
};

export const readJourney = (): Journey | null => {
  const store = storage();
  if (!store) return null;
  const journey = parseJourney(store.getItem(KEY));
  if (!journey) return null;
  if (isReloadNavigation()) return journey;
  try {
    store.removeItem(KEY);
  } catch {
    return null;
  }
  return null;
};

export const writeJourney = (journey: Journey) => {
  const store = storage();
  if (!store) return;
  try {
    const kept = parseJourney(store.getItem(KEY));
    const next = { ...journey, description: journey.description || kept?.description || '' };
    const aboutSaved = next.aboutMe.cities.length > 0
      || next.aboutMe.workAuthorizedIn.length > 0
      || next.aboutMe.languages.length > 0
      || next.aboutMe.workRightsAnswered
      || next.aboutMe.needsSponsorship;
    if (!next.description.trim() && !next.openId && Object.keys(next.packs).length === 0 && !aboutSaved && !next.hintCountry) {
      store.removeItem(KEY);
      return;
    }
    store.setItem(KEY, JSON.stringify(next));
  } catch {
    return;
  }
};

export const rememberWordsForReload = (words: string) => {
  const store = storage();
  if (!store) return;
  const kept = parseJourney(store.getItem(KEY));
  if (!kept && !words.trim()) return;
  writeJourney({
    description: words,
    aboutMe: kept?.aboutMe ?? EMPTY_ABOUT_ME,
    openId: kept?.openId ?? null,
    packs: kept?.packs ?? {},
    hintCountry: kept?.hintCountry ?? null,
  });
};

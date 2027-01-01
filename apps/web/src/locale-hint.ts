import { PLACES } from '../../../packages/core/src/vocab.ts';
import seFile from '../../../engine/locale/se.json' with { type: 'json' };
import usFile from '../../../engine/locale/us.json' with { type: 'json' };
import { formatDateShort } from './direction-data.ts';
import type { DestinationKind } from './direction-machine.ts';
import type { AboutMe } from './tracking-store.ts';

export type HintLocale = 'SE' | 'US';

export const NEUTRAL_HINT = 'Ask one person who does this work how they got in.';
export const COUNTRY_QUESTION = 'Which country are you looking in?';

type HintSource = { id: string; url: string };
type HintRow = {
  kind: string;
  text: string;
  source: ReadonlyArray<HintSource>;
  as_of: string;
  evidence: 'measured' | 'hypothesis';
};
type LocaleFile = { locale: HintLocale; as_of: string; hints: ReadonlyArray<HintRow> };

const FILES: Readonly<Record<HintLocale, LocaleFile>> = {
  SE: seFile as LocaleFile,
  US: usFile as LocaleFile,
};

const KIND_KEY: Readonly<Record<DestinationKind, string>> = {
  listing: 'job',
  project: 'project',
  collaboration: 'collaboration',
  study: 'study path',
  person: 'people',
  skill: 'skill',
};

const placeHit = (region: 'SE' | 'US', text: string): boolean => {
  const row = PLACES.find(([code]) => code === region);
  return row ? row[1].test(text) : false;
};

export function localeFromPlace(description: string, aboutMe: AboutMe): HintLocale | null {
  const text = [description, ...aboutMe.cities].join(' ');
  const se = placeHit('SE', text);
  const us = placeHit('US', text);
  if (se && !us) return 'SE';
  if (us && !se) return 'US';
  return null;
}

export function hintLocaleOf(description: string, aboutMe: AboutMe, chosen: HintLocale | null): HintLocale | null {
  return localeFromPlace(description, aboutMe) ?? chosen;
}

export function shownHint(locale: HintLocale, kind: DestinationKind): HintRow | null {
  const key = KIND_KEY[kind];
  const row = FILES[locale].hints.find(hint => hint.kind === key && hint.evidence === 'measured');
  if (!row || row.source.length === 0 || !row.as_of || !row.text) return null;
  if (row.source.some(item => !item.id || !item.url)) return null;
  return row;
}

export function profileAsOf(locale: HintLocale): string {
  return FILES[locale].as_of;
}

export function profileIsStale(asOf: string, now: Date = new Date()): boolean {
  const then = Date.parse(asOf);
  if (!Number.isFinite(then)) return false;
  const limit = new Date(then);
  limit.setUTCFullYear(limit.getUTCFullYear() + 1);
  return now.getTime() > limit.getTime();
}

export function staleCheckedLine(asOf: string): string {
  return `Advice checked ${formatDateShort(asOf)}.`;
}

export function localeFiles(): ReadonlyArray<LocaleFile> {
  return [FILES.SE, FILES.US];
}

import { isLocationPart, type MatchRow } from '../../../packages/core/src/index.ts';

export const APPLY_SEND_NOTICE =
  'This page never applies or sends on your behalf. A person must confirm, then open the posting themselves.';

export type CvOutline = {
  roleId: string;
  title: string;
  company: string;
  emphasize: ReadonlyArray<string>;
  lead: string;
  notice: string;
};

const GENERIC = new Set(['senior', 'staff', 'junior', 'lead', 'principal', 'mid', 'mid-level', 'engineer', 'engineers', 'engineering', 'developer', 'software', 'years', 'year', 'experience', 'i', 'am', 'a', 'an', 'the', 'my', 'of', 'on', 'working', 'building', 'who', 'writes', 'every', 'day', 'based', 'remote', 'hybrid']);
const PHRASE_SPLIT = /[,;.\n()]|\b(?:and|with|in|at|using|plus)\b/i;
const words = (s: string) => s.toLowerCase().match(/[a-z0-9][a-z0-9+#.-]*/g) ?? [];
export const FACT = /^(?:Region|Open when|Level fits|Posting level|One level above|Seniority not stated|Location not confirmed|Remote policy|Work mode|Status unknown|Also listed)/;

export function typedPhrases(description: string): ReadonlyArray<string> {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const part of description.split(PHRASE_SPLIT)) {
    let run: string[] = [];
    const flush = () => {
      const phrase = run.join(' ').replace(/[^\p{L}\p{N}+#.\- ]/gu, '').trim();
      run = [];
      const key = phrase.toLowerCase();
      if (!phrase || seen.has(key) || isLocationPart(phrase)) return;
      seen.add(key);
      out.push(phrase.charAt(0).toUpperCase() + phrase.slice(1));
    };
    for (const w of part.trim().split(/\s+/)) {
      if (!w || GENERIC.has(w.toLowerCase()) || /^\d+\+?$/.test(w)) flush(); else run.push(w);
    }
    flush();
  }
  return out;
}

const andList = (xs: ReadonlyArray<string>) => (xs.length < 2 ? xs.join('') : `${xs.slice(0, -1).join(', ')} and ${xs[xs.length - 1]}`);

export function leadLine(phrases: ReadonlyArray<string>, description: string): string {
  if (!phrases.length) return '';
  const typed = phrases.map(p => {
    const at = description.toLowerCase().indexOf(p.toLowerCase());
    return at < 0 ? p : description.slice(at, at + p.length);
  });
  const rest = typed.slice(2);
  return `Open with your ${andList(typed.slice(0, 2))} work${rest.length ? `, then show ${andList(rest)}` : ''}.`;
}

export function buildCvOutline(description: string, row: MatchRow): CvOutline {
  const posting = new Set(words([row.title, row.summary ?? '', ...row.reasons.filter(r => !FACT.test(r))].join(' ')));
  const phrases = typedPhrases(description);
  const hits = phrases.filter(p => words(p).some(w => posting.has(w)));
  const emphasize = [...hits, ...phrases.filter(p => !hits.includes(p))].slice(0, 5);
  return {
    roleId: row.id,
    title: row.title,
    company: row.company,
    emphasize,
    lead: leadLine(emphasize, description),
    notice: 'This outline is built in your browser from the text on this page and public posting facts. It is not a submitted CV and nothing is sent.',
  };
}

export type ApplyPack = {
  roleId: string;
  title: string;
  company: string;
  url: string;
  location: string | null;
  remote: string;
  status: string;
  reasons: ReadonlyArray<string>;
  checklist: ReadonlyArray<string>;
  notice: string;
};

export function buildApplyPack(row: MatchRow): ApplyPack {
  return {
    roleId: row.id,
    title: row.title,
    company: row.company,
    url: row.url,
    location: row.location,
    remote: row.remote,
    status: row.status,
    reasons: row.reasons.filter(r => !FACT.test(r)).slice(0, 5),
    checklist: [
      'Read the live posting end to end.',
      'Check that the role is still open.',
      'Lead with the points that fit, in your own words.',
      'Apply on the employer\'s page.',
    ],
    notice: APPLY_SEND_NOTICE,
  };
}

import {
  fdeDemoted,
  keepByPlace,
  match,
  orderByPlace,
  placePrefsFrom,
  regionUnknown,
  STALE_DAYS,
  type HiddenRow,
  type MatchProfile,
  type MatchResult,
  type MatchRow,
  type PublicPool,
  type PublicRow,
  type ScoreTrace,
  type Understood,
} from '../../../packages/core/src/index.ts';
import { KIND_APPROVAL, KIND_HANDOFF, KIND_LABEL } from './direction-catalog.ts';
import { DESTINATION_KINDS, type DestinationKind, type Move } from './direction-machine.ts';
import { createConnectorRegistry, runtimeConnectors, type Connector, type ConnectorFailure } from './connectors.ts';
import { buildApplyPack, buildCvOutline, typedPhrases } from './page-tools.ts';
import type { AboutMe, TrackedMove } from './tracking-store.ts';

export const MONTHS_STALE_DAYS = 90;
export const POOL_EXPIRED_DAYS = 120;

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'] as const;
const DAY_MS = 86_400_000;
const SWEDISH_HINT = /\b(?:utvecklare|ingenjör|svenska|stockholm|göteborg|malmö)\b/i;

export type DirectionMove = Move & {
  kindLabel: string;
  organisationName: string | null;
  location: string | null;
  remote: 'remote' | 'hybrid' | 'onsite' | 'unknown';
  region: string | null;
  requiredLanguage: string | null;
  likelyStale: boolean;
  flagged: boolean;
  flagReason: string | null;
  flagCode: string | null;
  visaSponsorship: boolean | null;
  approvalNote: string;
  handoffLabel: string;
  actionUrl: string | null;
  gaps: ReadonlyArray<string>;
  trace?: ScoreTrace;
  matchRow?: MatchRow;
};

export type ContextualPrompt = {
  kind: 'place' | 'workRights' | 'language';
  prompt: string;
  valueHint: string;
};

export type PackField = {
  id: string;
  label: string;
  text: string;
};

export type DirectionPackData = {
  fields: ReadonlyArray<PackField>;
  checklist: ReadonlyArray<string>;
  gaps: ReadonlyArray<string>;
  approvalPrompt: string;
  handoffLabel: string;
};

export type DirectionBuildResult = {
  directionSentence: string;
  wordsLine: string;
  activeMoves: ReadonlyArray<DirectionMove>;
  flaggedMoves: ReadonlyArray<DirectionMove>;
  alternatives: ReadonlyArray<DirectionMove>;
  marketUsable: boolean;
  poolStaleWarning: string | null;
  connectorFailures: ReadonlyArray<ConnectorFailure>;
  error: string | null;
  outsidePlaceCount: number;
  outsidePlaceIds: ReadonlyArray<string>;
  placeLabel: string | null;
};

const REGION_LABEL: Readonly<Record<string, string>> = {
  SE: 'Sweden',
  EU: 'European Union',
  UK: 'United Kingdom',
  US: 'United States',
  CA: 'Canada',
  LATAM: 'Latin America',
  APAC: 'Asia Pacific',
  MEA: 'Middle East and Africa',
};

export function regionLabel(region: string | null): string {
  if (!region || regionUnknown(region) || region === 'remote-anywhere') return 'Unknown';
  return REGION_LABEL[region] ?? region;
}

export function plainPlaceText(text: string | null): string | null {
  if (!text) return text;
  return text.replace(/\b(SE|EU|UK|US|CA|LATAM|APAC|MEA)\b/g, code => REGION_LABEL[code] ?? code);
}

export function placeLabelOf(aboutMe: AboutMe, description: string): string | null {
  const city = aboutMe.cities.map(v => v.trim()).find(Boolean);
  if (city) return city;
  const prefs = placePrefsFrom({
    description,
    cities: aboutMe.cities,
    workAuthorizedIn: aboutMe.workAuthorizedIn,
  });
  if (prefs.includes('SE')) return 'Sweden';
  const first = prefs[0];
  return first ? regionLabel(first) : null;
}

const listingPlaceRows = (moves: ReadonlyArray<DirectionMove>) =>
  moves
    .filter(move => move.kind === 'listing')
    .map(move => ({
      id: move.id,
      region: move.region,
      remote: move.remote,
      location: move.location,
      likelyStale: move.likelyStale,
      title: move.title,
      postedAt: move.postedAt,
    }));

const rankingKey = (
  moves: ReadonlyArray<DirectionMove>,
  description: string,
  aboutMe: AboutMe,
): string => {
  const prefs = placePrefsFrom({
    description,
    cities: aboutMe.cities,
    workAuthorizedIn: aboutMe.workAuthorizedIn,
  });
  const now = new Date();
  return orderByPlace(
    listingPlaceRows(moves),
    prefs,
    row => row.likelyStale,
    row => fdeDemoted(row.title, row.postedAt, now),
  ).map(row => row.id).join('|');
};

const rankingWouldChange = (
  description: string,
  aboutMe: AboutMe,
  moves: ReadonlyArray<DirectionMove>,
  next: AboutMe,
): boolean => rankingKey(moves, description, aboutMe) !== rankingKey(moves, description, next);

export function formatDateShort(iso: string | null): string {
  if (!iso) return 'Unknown';
  const t = Date.parse(iso);
  if (!Number.isFinite(t)) return 'Unknown';
  const d = new Date(t);
  return `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]} ${d.getUTCFullYear()}`;
}

export function postedLabel(postedAt: string | null): string {
  return postedAt ? `Posted: ${formatDateShort(postedAt)}` : 'Posted: Unknown';
}

export function postedDateUnknown(postedAt: string | null): boolean {
  if (!postedAt) return true;
  return !Number.isFinite(Date.parse(postedAt)) || formatDateShort(postedAt) === 'Unknown';
}

const nbsp = (text: string): string => text.replaceAll(' ', '\u00a0');

export function postedLine(
  title: string,
  postedAt: string | null,
  now: Date = new Date(),
): { text: string; umber: boolean } {
  if (postedDateUnknown(postedAt)) return { text: 'Posted: Unknown.', umber: true };
  const age = ageDaysBetween(postedAt, now) ?? 0;
  const ageText = age === 1 ? '1 day ago.' : `${age} days ago.`;
  const umber = fdeDemoted(title, postedAt, now) || age >= MONTHS_STALE_DAYS;
  return { text: `Posted:\u00a0${nbsp(formatDateShort(postedAt))}, ${nbsp(ageText)}`, umber };
}

export function checkedLabel(checkedAt: string): string {
  return `checked ${formatDateShort(checkedAt)}`;
}

export function ageDaysBetween(iso: string | null, reference: Date): number | null {
  if (!iso) return null;
  const t = Date.parse(iso);
  if (!Number.isFinite(t)) return null;
  return Math.max(0, Math.floor((reference.getTime() - t) / DAY_MS));
}

export function isLikelyStale(postedAt: string | null, checkedAt: string, now: Date = new Date()): boolean {
  const checkedTime = Date.parse(checkedAt);
  const ref = Number.isFinite(checkedTime) && checkedTime > now.getTime() ? new Date(checkedTime) : now;
  const age = ageDaysBetween(postedAt, ref);
  return age !== null && age >= MONTHS_STALE_DAYS;
}

export function dwellLabel(postedAt: string | null, checkedAt: string, now: Date = new Date()): string {
  const checked = formatDateShort(checkedAt);
  if (!postedAt) return `Posted: Unknown · checked ${checked}`;
  const age = ageDaysBetween(postedAt, now);
  if (age === null) return `Posted: Unknown · checked ${checked}`;
  const postedText = age === 0 ? 'Posted today' : age === 1 ? 'Posted 1 day ago' : `Posted ${age} days ago`;
  return `${postedText} · checked ${checked}`;
}

export function deriveDirection(description: string, understood: Understood | null): string {
  const lower = description.toLowerCase();
  if (understood?.goal.length) {
    const base = understood.roles[0] ?? understood.skills[0] ?? 'engineering';
    return `${capitalise(base)} work, toward ${understood.goal[0]}`;
  }
  if (/\b(?:ml|machine learning|llm|inference|model)\b/.test(lower)) return 'Applied machine learning, toward reliable model systems';
  if (/\b(?:backend|go|golang|postgres|distributed|storage)\b/.test(lower)) return 'Backend systems, toward platform work';
  if (/\b(?:frontend|react|css|ui|accessibility)\b/.test(lower)) return 'Web interfaces, toward product engineering';
  if (/\b(?:full[\s-]?stack|typescript|node)\b/.test(lower)) return 'Full-stack systems, toward product architecture';
  if (/\b(?:platform|infra|kubernetes|devops|sre)\b/.test(lower)) return 'Platform infrastructure, toward durable developer systems';
  if (/\b(?:lead|staff|principal|manager|director)\b/.test(lower)) return 'Engineering leadership, toward resilient teams';
  const phrases = typedPhrases(description);
  if (phrases.length >= 2) return `${phrases[0]} work, toward ${phrases[1]!.toLowerCase()} systems`;
  if (phrases.length === 1) return `${phrases[0]} work, toward deeper systems ownership`;
  return 'Practical engineering work, toward your next step';
}

export function wordsLineOf(description: string): string {
  const phrases = typedPhrases(description).slice(0, 4);
  return phrases.length > 0 ? `From your words: ${phrases.join(', ')}.` : 'From your words.';
}

const capitalise = (s: string): string => (s ? s.charAt(0).toUpperCase() + s.slice(1) : s);

const orgKey = (org: string | null): string => (org ? org.trim().toLowerCase() : '');

const rowOrg = (move: Move): string | null => {
  if (move.kind === 'listing' || move.kind === 'project' || move.kind === 'collaboration') return move.organisation;
  if (move.kind === 'study') return move.provider;
  return null;
};

const rowUrl = (move: Move): string | null => {
  if (move.kind === 'listing' || move.kind === 'project' || move.kind === 'collaboration' || move.kind === 'study') return move.url;
  if (move.kind === 'person') return move.publicProfileUrl;
  return null;
};

const plainReasonForListing = (row: MatchRow): string => {
  if (row.summary) return row.summary;
  const hit = row.reasons.find(r => r.startsWith('Title matches') || r.startsWith('Tagged with') || r.startsWith('Toward your goal'));
  if (!hit) return 'Matches the work you described.';
  return hit.replace(/^Title matches what you do:\s*/, 'Fits: ').replace(/^Tagged with:\s*/, 'Uses: ').replace(/\.?$/, '.');
};

const gapsForListing = (row: MatchRow, raw: PublicRow | undefined): ReadonlyArray<string> => {
  const gaps: string[] = [];
  if (row.status !== 'open') gaps.push('Posting status was unknown when last checked; verify it is still open.');
  if (row.remote === 'unknown') gaps.push('Work mode is not stated in the public listing.');
  if (raw?.visa_sponsorship === null || raw?.visa_sponsorship === undefined) gaps.push('Visa sponsorship is not stated in the public listing.');
  if (!row.seniority) gaps.push('Level is not stated in the posting.');
  if (gaps.length === 0) gaps.push('Read the full posting to check team expectations not listed in public facts.');
  return gaps;
};

const toListingMove = (row: MatchRow, raw: PublicRow | undefined, now: Date): DirectionMove => {
  const postedAt = raw?.posted_at ?? null;
  const checkedAt = row.lastChecked;
  const likelyStale = isLikelyStale(postedAt, checkedAt, now);
  return {
    id: row.id,
    kind: 'listing',
    kindLabel: KIND_LABEL.listing,
    title: row.title,
    source: raw?.source ?? 'pool',
    postedAt,
    checkedAt,
    reason: plainReasonForListing(row),
    organisation: row.company,
    organisationName: row.company,
    url: row.url,
    actionUrl: row.url,
    location: row.location,
    remote: row.remote,
    region: row.region,
    requiredLanguage: SWEDISH_HINT.test(row.title) ? 'Swedish' : null,
    likelyStale,
    flagged: false,
    flagReason: null,
    flagCode: null,
    visaSponsorship: raw?.visa_sponsorship ?? null,
    approvalNote: KIND_APPROVAL.listing,
    handoffLabel: KIND_HANDOFF.listing,
    gaps: gapsForListing(row, raw),
    trace: row.trace,
    matchRow: row,
  };
};

const toFlaggedFromHidden = (h: HiddenRow, raw: PublicRow | undefined, checkedFallback: string, now: Date): DirectionMove => {
  const postedAt = raw?.posted_at ?? null;
  const checkedAt = raw?.status_checked_at ?? checkedFallback;
  return {
    id: h.id,
    kind: 'listing',
    kindLabel: KIND_LABEL.listing,
    title: h.title,
    source: raw?.source ?? 'pool',
    postedAt,
    checkedAt,
    reason: h.detail,
    organisation: h.company,
    organisationName: h.company,
    url: h.url,
    actionUrl: h.url,
    location: raw?.location ?? null,
    remote: raw?.remote ?? 'unknown',
    region: raw?.region ?? null,
    requiredLanguage: SWEDISH_HINT.test(h.title) ? 'Swedish' : null,
    likelyStale: isLikelyStale(postedAt, checkedAt, now),
    flagged: true,
    flagReason: h.detail,
    flagCode: h.reason,
    visaSponsorship: raw?.visa_sponsorship ?? null,
    approvalNote: KIND_APPROVAL.listing,
    handoffLabel: KIND_HANDOFF.listing,
    gaps: ['Flagged during screening. Confirm the detail on the employer posting before acting.'],
  };
};

const deriveSkillMoves = (description: string, checkedAt: string, listingRows: ReadonlyArray<MatchRow>): DirectionMove[] => {
  const phrases = typedPhrases(description);
  const lower = description.toLowerCase();
  const candidates: Array<{ id: string; title: string; reason: string; resources: string[]; match: boolean }> = [
    {
      id: 'skill:distributed-storage',
      title: 'Distributed storage and failure recovery',
      reason: 'Builds the systems skill backend and platform listings repeatedly ask for.',
      resources: ['Designing Data-Intensive Applications notes', 'Raft consensus paper and lab'],
      match: /\b(?:go|golang|backend|postgres|distributed|rust|java|systems)\b/.test(lower),
    },
    {
      id: 'skill:web-state-and-a11y',
      title: 'Explicit state machines and WCAG accessibility',
      reason: 'Strengthens complex client flows without brittle effect chains.',
      resources: ['W3C ARIA Authoring Practices', 'Statecharts for UI flows'],
      match: /\b(?:react|typescript|javascript|frontend|fullstack|web)\b/.test(lower),
    },
    {
      id: 'skill:ml-evals',
      title: 'Offline evaluation and latency profiling',
      reason: 'Turns model experiments into measurable, shippable systems.',
      resources: ['Eval harness design checklist', 'Serving latency profiling guide'],
      match: /\b(?:ml|machine|learning|llm|python|ai|inference)\b/.test(lower),
    },
  ];
  const matched = candidates.filter(c => c.match);
  const chosen = matched.length > 0 ? matched : [
    {
      id: 'skill:from-your-words',
      title: phrases[0] ? `Deepen ${phrases[0]} architecture` : 'Systems design and verification',
      reason: 'Derived directly from your own words as a concrete next capability.',
      resources: ['Write a one-page design note', 'Build a small verified prototype'],
      match: true,
    },
  ];
  const listingHint = listingRows[0]?.title;
  return chosen.map(item => ({
    id: item.id,
    kind: 'skill',
    kindLabel: KIND_LABEL.skill,
    title: item.title,
    source: 'browser-derived',
    postedAt: null,
    checkedAt,
    reason: listingHint ? `${item.reason}` : item.reason,
    resources: item.resources,
    organisationName: null,
    location: null,
    remote: 'remote',
    region: 'remote-anywhere',
    requiredLanguage: null,
    likelyStale: false,
    flagged: false,
    flagReason: null,
    flagCode: null,
    visaSponsorship: null,
    approvalNote: KIND_APPROVAL.skill,
    handoffLabel: KIND_HANDOFF.skill,
    actionUrl: null,
    gaps: ['Derived locally from your words; verify which gaps matter most for your target moves.'],
  }));
};

const deriveStudyMoves = (description: string, checkedAt: string, listingRows: ReadonlyArray<MatchRow>): DirectionMove[] => {
  const phrases = typedPhrases(description).slice(0, 3);
  const topic = phrases.length > 0 ? phrases.join(', ') : 'the work you described';
  const listingHint = listingRows[0];
  const title = phrases[0]
    ? `Self-directed study: ${phrases[0]}`
    : 'Self-directed study from your direction';
  const reason = listingHint
    ? `Built from your words (${topic}) alongside matched roles such as ${listingHint.title}.`
    : `Built directly from your own words (${topic}) while no study source is connected.`;
  return [{
    id: 'study:from-your-words',
    kind: 'study',
    kindLabel: KIND_LABEL.study,
    title,
    source: 'browser-derived',
    postedAt: null,
    checkedAt,
    reason,
    provider: null,
    url: null,
    organisationName: null,
    location: null,
    remote: 'remote',
    region: 'remote-anywhere',
    requiredLanguage: null,
    likelyStale: false,
    flagged: false,
    flagReason: null,
    flagCode: null,
    visaSponsorship: null,
    approvalNote: KIND_APPROVAL.study,
    handoffLabel: KIND_HANDOFF.study,
    actionUrl: null,
    gaps: ['Derived locally from your own words; no study source is connected yet.'],
  }];
};

const emptyKindOverrides = (): ReadonlySet<DestinationKind> => {
  const host = globalThis as unknown as { __kanithanjEmptyKinds?: ReadonlyArray<DestinationKind> };
  return new Set(Array.isArray(host.__kanithanjEmptyKinds) ? host.__kanithanjEmptyKinds : []);
};

const enrichConnectorMove = (move: Move, now: Date): DirectionMove => ({
  ...move,
  kindLabel: KIND_LABEL[move.kind],
  organisationName: rowOrg(move),
  location: null,
  remote: 'unknown',
  region: null,
  requiredLanguage: null,
  likelyStale: isLikelyStale(move.postedAt, move.checkedAt, now),
  flagged: false,
  flagReason: null,
  flagCode: null,
  visaSponsorship: null,
  approvalNote: KIND_APPROVAL[move.kind],
  handoffLabel: KIND_HANDOFF[move.kind],
  actionUrl: rowUrl(move),
  gaps: ['Check the source directly for details not provided by the connector.'],
});

export function parsePastedMove(text: string, kind: DestinationKind, checkedAt: string): DirectionMove | null {
  const clean = text.trim();
  if (!clean) return null;
  const urlMatch = clean.match(/https?:\/\/[^\s)]+/);
  const url = urlMatch ? urlMatch[0] : null;
  const titleText = clean.replace(/https?:\/\/[^\s)]+/g, '').trim() || url || 'Added move';
  const title = titleText.slice(0, 120);
  const id = `local:${kind}:${title.toLowerCase().replace(/[^a-z0-9]+/g, '-').slice(0, 32)}`;
  const base = {
    id,
    title,
    source: 'person-added',
    postedAt: null,
    checkedAt,
    reason: 'Added by you from a pasted link or note.',
    kindLabel: KIND_LABEL[kind],
    organisationName: null,
    location: null,
    remote: 'unknown' as const,
    region: null,
    requiredLanguage: null,
    likelyStale: false,
    flagged: false,
    flagReason: null,
    flagCode: null,
    visaSponsorship: null,
    approvalNote: KIND_APPROVAL[kind],
    handoffLabel: KIND_HANDOFF[kind],
    actionUrl: url,
    gaps: ['Added by you; verify terms, dates and requirements directly.'],
  };
  if (kind === 'listing') return { ...base, kind: 'listing', organisation: 'Pasted listing', organisationName: 'Pasted listing', url: url ?? 'https://example.com' };
  if (kind === 'project') return { ...base, kind: 'project', organisation: null, url };
  if (kind === 'collaboration') return { ...base, kind: 'collaboration', organisation: null, url };
  if (kind === 'study') return { ...base, kind: 'study', provider: null, url };
  if (kind === 'person') return { ...base, kind: 'person', publicProfileUrl: url };
  return { ...base, kind: 'skill', resources: url ? [url] : [] };
}

const applyLanguageScreening = (move: DirectionMove, aboutMe: AboutMe): DirectionMove => {
  if (!move.requiredLanguage || aboutMe.languages.length === 0) return move;
  const has = aboutMe.languages.some(l => l.trim().toLowerCase() === move.requiredLanguage!.toLowerCase());
  if (has) return move;
  return {
    ...move,
    flagged: true,
    flagCode: 'missing-language',
    flagReason: `Needs your decision: requires ${move.requiredLanguage}`,
  };
};

const applySameOrgRule = (
  moves: ReadonlyArray<DirectionMove>,
  trackedMoves: ReadonlyArray<TrackedMove>,
  keptIds: ReadonlySet<string>,
): { active: DirectionMove[]; flagged: DirectionMove[] } => {
  const active: DirectionMove[] = [];
  const flagged: DirectionMove[] = [];
  const activeOrgs = new Set<string>();
  const trackedIds = new Set<string>();
  for (const t of trackedMoves) {
    if (t.outcome !== 'declined' && t.outcome !== 'captured') {
      trackedIds.add(t.id);
      const k = orgKey(t.organisation);
      if (k) activeOrgs.add(k);
    }
  }
  for (const m of moves) {
    if (m.flagged && !keptIds.has(m.id) && !trackedIds.has(m.id)) {
      flagged.push(m);
      continue;
    }
    const k = orgKey(m.organisationName);
    if (k && activeOrgs.has(k) && !keptIds.has(m.id) && !trackedIds.has(m.id)) {
      flagged.push({
        ...m,
        flagged: true,
        flagCode: 'same-organisation',
        flagReason: `Needs your decision: second active move at ${m.organisationName}`,
      });
      continue;
    }
    if (k) activeOrgs.add(k);
    active.push({ ...m, flagged: false });
  }
  return { active, flagged };
};

export function interleaveByKind(moves: ReadonlyArray<DirectionMove>): DirectionMove[] {
  const buckets = new Map<DestinationKind, DirectionMove[]>();
  for (const k of DESTINATION_KINDS) buckets.set(k, []);
  for (const m of moves) buckets.get(m.kind)!.push(m);
  const out: DirectionMove[] = [];
  let added = true;
  while (added) {
    added = false;
    for (const k of DESTINATION_KINDS) {
      const next = buckets.get(k)!.shift();
      if (next) {
        out.push(next);
        added = true;
      }
    }
  }
  return out;
}

export function buildDirection(params: {
  description: string;
  pool: PublicPool;
  aboutMe: AboutMe;
  trackedMoves: ReadonlyArray<TrackedMove>;
  keptIds: ReadonlySet<string>;
  droppedIds: ReadonlySet<string>;
  pastedMoves?: ReadonlyArray<DirectionMove>;
  connectors?: ReadonlyArray<Connector>;
  emptyKinds?: ReadonlySet<DestinationKind>;
  now?: Date;
}): DirectionBuildResult {
  const now = params.now ?? new Date();
  const emptyKinds = params.emptyKinds ?? emptyKindOverrides();
  const rawById = new Map(params.pool.rows.map(r => [r.id, r]));
  const checkedFallback = params.pool.checkedRange.to;
  const poolAge = ageDaysBetween(checkedFallback, now);
  const poolStaleWarning = poolAge !== null && poolAge > STALE_DAYS
    ? `Stale data: last checked ${formatDateShort(checkedFallback)} (${poolAge} days ago). Some items may have closed.`
    : null;

  const ask: MatchProfile = {
    description: params.description,
    cities: params.aboutMe.cities,
    needsSponsorship: params.aboutMe.needsSponsorship,
    workAuthorizedIn: params.aboutMe.workAuthorizedIn,
  };
  const matchRes = match(ask, params.pool, { limit: params.pool.rows.length, now });
  let understood: Understood | null = null;
  let listingMoves: DirectionMove[] = [];
  let hiddenFlagged: DirectionMove[] = [];
  let outsidePlaceCount = 0;
  let outsidePlaceIds: string[] = [];
  let placeLabel: string | null = null;
  let matchResult: MatchResult | null = null;
  let error: string | null = null;

  if (matchRes.isOk()) {
    matchResult = matchRes.value;
    understood = matchResult.understood;
    const ranked = [
      ...matchResult.groups.fitsNow,
      ...matchResult.groups.stepTowardGoal,
      ...matchResult.groups.stretch,
    ];
    if (!emptyKinds.has('listing')) {
      const prefs = placePrefsFrom({
        description: params.description,
        cities: params.aboutMe.cities,
        workAuthorizedIn: params.aboutMe.workAuthorizedIn,
      });
      const listingRows = ranked.map(r => toListingMove(r, rawById.get(r.id), now));
      const split = keepByPlace(listingRows, prefs);
      outsidePlaceCount = split.outsideCount;
      outsidePlaceIds = split.outside.map(row => row.id);
      placeLabel = placeLabelOf(params.aboutMe, params.description);
      listingMoves = orderByPlace(
        listingRows,
        prefs,
        m => m.likelyStale,
        m => fdeDemoted(m.title, m.postedAt, now),
      );
      hiddenFlagged = matchResult.hidden.map(h => toFlaggedFromHidden(h, rawById.get(h.id), checkedFallback, now));
    }
  } else if (matchRes.error.kind === 'InputEmpty' || matchRes.error.kind === 'InputTooShort' || matchRes.error.kind === 'InputTooLong' || matchRes.error.kind === 'PiiDetected') {
    error = matchRes.error.kind === 'PiiDetected'
      ? 'This looks like personal details. Matching does not need them.'
      : matchRes.error.kind === 'InputTooLong'
        ? 'Please shorten your description to under 2,000 characters.'
        : 'At least 20 characters.';
  }

  const registry = createConnectorRegistry(params.connectors ?? runtimeConnectors());
  const connectorRes = registry.queryMoves({ description: params.description, kinds: DESTINATION_KINDS });
  const connectorMoves = connectorRes.moves
    .filter(m => !emptyKinds.has(m.kind))
    .map(m => enrichConnectorMove(m, now));

  const fitsNow = matchResult ? matchResult.groups.fitsNow : [];
  const derivedSkills = emptyKinds.has('skill')
    ? []
    : deriveSkillMoves(params.description, checkedFallback, fitsNow);

  const pasted = params.pastedMoves ?? [];
  const allCandidates = [...listingMoves, ...connectorMoves, ...derivedSkills, ...pasted]
    .filter(m => !params.droppedIds.has(m.id))
    .map(m => applyLanguageScreening(m, params.aboutMe));

  const hiddenFiltered = hiddenFlagged.filter(m => !params.droppedIds.has(m.id));
  const { active: screenedActive, flagged: screenedFlagged } = applySameOrgRule(
    [...allCandidates, ...hiddenFiltered],
    params.trackedMoves,
    params.keptIds,
  );

  const orderedActive = interleaveByKind(screenedActive);
  const poolEmptyOrExpired = params.pool.rows.length === 0 || (poolAge !== null && poolAge > POOL_EXPIRED_DAYS);
  const hasListingHits = listingMoves.length > 0;
  const marketUsable = !poolEmptyOrExpired && orderedActive.length > 0 && (hasListingHits || connectorMoves.length > 0);
  const nonListingActive = orderedActive.filter(m => m.kind !== 'listing');
  const fallbackSkills = nonListingActive.some(m => m.kind === 'skill')
    ? []
    : deriveSkillMoves(params.description, checkedFallback, fitsNow);
  const fallbackStudy = nonListingActive.some(m => m.kind === 'study')
    ? []
    : deriveStudyMoves(params.description, checkedFallback, fitsNow);
  const ensuredAlternatives = interleaveByKind([...nonListingActive, ...fallbackSkills, ...fallbackStudy]);

  return {
    directionSentence: deriveDirection(params.description, understood),
    wordsLine: wordsLineOf(params.description),
    activeMoves: orderedActive,
    flaggedMoves: screenedFlagged,
    alternatives: ensuredAlternatives,
    marketUsable,
    poolStaleWarning,
    connectorFailures: connectorRes.failures,
    error,
    outsidePlaceCount,
    outsidePlaceIds,
    placeLabel,
  };
}

export function contextualPromptFor(
  move: DirectionMove,
  aboutMe: AboutMe,
  description = '',
  moves: ReadonlyArray<DirectionMove> = [],
): ContextualPrompt | null {
  if (move.remote === 'onsite' && move.location && aboutMe.cities.length === 0) {
    const city = move.location.split(/[,|/]/)[0]?.trim() ?? move.location;
    const next: AboutMe = { ...aboutMe, cities: [city] };
    if (moves.length === 0 || rankingWouldChange(description, aboutMe, moves, next)) {
      return {
        kind: 'place',
        prompt: 'Which cities can you work on-site?',
        valueHint: `e.g. ${city}`,
      };
    }
  }
  if ((move.kind === 'listing' || move.kind === 'collaboration') && move.region && move.region !== 'remote-anywhere' && !regionUnknown(move.region) && !aboutMe.workRightsAnswered) {
    const name = regionLabel(move.region);
    const next: AboutMe = {
      ...aboutMe,
      workAuthorizedIn: [...aboutMe.workAuthorizedIn, name],
      workRightsAnswered: true,
    };
    if (name !== 'Unknown' && (moves.length === 0 || rankingWouldChange(description, aboutMe, moves, next))) {
      return {
        kind: 'workRights',
        prompt: 'Where are you allowed to work?',
        valueHint: 'e.g. Sweden, European Union',
      };
    }
  }
  if (move.requiredLanguage && !aboutMe.languages.some(l => l.trim().toLowerCase() === move.requiredLanguage!.toLowerCase())) {
    return {
      kind: 'language',
      prompt: `Uses ${move.requiredLanguage}. Which languages do you work in?`,
      valueHint: `e.g. English, ${move.requiredLanguage}`,
    };
  }
  return null;
}

export function buildDirectionPack(description: string, move: DirectionMove): DirectionPackData {
  if (move.kind === 'listing' && move.matchRow) {
    const outline = buildCvOutline(description, move.matchRow);
    const applyPack = buildApplyPack(move.matchRow);
    const emphasisLines = outline.emphasize.length > 0
      ? [outline.lead, ...outline.emphasize.map(item => `- ${item}`)].join('\n')
      : outline.lead || 'Lead with your most relevant recent work.';
    const noteText = [
      `Role: ${move.title} at ${move.organisation}`,
      outline.lead,
      move.reason,
    ].filter(Boolean).join('\n');
    return {
      fields: [
        { id: 'cv-emphasis', label: 'CV emphasis', text: emphasisLines },
        { id: 'intro-note', label: 'Intro note', text: noteText },
        { id: 'checklist', label: 'Checklist', text: applyPack.checklist.join('\n') },
      ],
      checklist: applyPack.checklist,
      gaps: move.gaps,
      approvalPrompt: move.approvalNote,
      handoffLabel: move.handoffLabel,
    };
  }
  const phrases = typedPhrases(description).slice(0, 4);
  const workSummary = phrases.length > 0 ? `Background: ${phrases.join(', ')}.` : 'Background from your own words.';
  const introText = [
    move.title,
    workSummary,
    move.reason,
  ].join('\n');
  const checklist = [
    `Confirm the ${move.kindLabel.toLowerCase()} details directly at the source.`,
    'Keep every claim grounded in your own work.',
    move.approvalNote,
  ];
  return {
    fields: [
      { id: 'proposal', label: move.kind === 'skill' ? 'Study plan' : 'Message draft', text: introText },
      { id: 'relevant-work', label: 'Relevant work', text: phrases.length > 0 ? phrases.map(p => `- ${p}`).join('\n') : workSummary },
      { id: 'checklist', label: 'Checklist', text: checklist.join('\n') },
    ],
    checklist,
    gaps: move.gaps,
    approvalPrompt: move.approvalNote,
    handoffLabel: move.handoffLabel,
  };
}

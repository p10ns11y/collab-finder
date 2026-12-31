import {
  match,
  STALE_DAYS,
  type MatchProfile,
  type MatchResult,
  type MatchRow,
  type PublicPool,
  type PublicRow,
  type ScoreTrace,
  type Understood,
} from '../../../packages/core/src/index.ts';
import { defaultConnectorRegistry, type ConnectorRegistry } from './connectors.ts';
import { DESTINATION_KINDS, type DestinationKind, type Move } from './direction-machine.ts';
import type { AboutMe, TrackedMoveRecord } from './local-store.ts';
import { buildApplyPack, buildCvOutline, FACT, typedPhrases } from './page-tools.ts';

export const LIKELY_STALE_POSTED_DAYS = 90;

export type KindMeta = {
  kind: DestinationKind;
  label: string;
  plural: string;
  approvalLead: string;
  handoffText: string;
  openActionLabel: string;
  markMovedLabel: string;
};

export const KIND_META: Record<DestinationKind, KindMeta> = {
  listing: {
    kind: 'listing',
    label: 'Job listing',
    plural: 'Job listings',
    approvalLead: 'Approve the CV emphasis and answers. You submit on the employer\'s form.',
    handoffText: 'Open the employer\'s form. You press Submit.',
    openActionLabel: 'Open posting',
    markMovedLabel: 'I submitted on the employer\'s form',
  },
  project: {
    kind: 'project',
    label: 'Project',
    plural: 'Projects',
    approvalLead: 'Approve the contribution or proposal. You start it or send it.',
    handoffText: 'Open the project page. You start or send your contribution.',
    openActionLabel: 'Open project',
    markMovedLabel: 'I started or sent this contribution',
  },
  collaboration: {
    kind: 'collaboration',
    label: 'Collaboration',
    plural: 'Collaborations',
    approvalLead: 'Approve the message and terms. You send it.',
    handoffText: 'Open the collaboration call. You send your message.',
    openActionLabel: 'Open collaboration',
    markMovedLabel: 'I sent this collaboration message',
  },
  study: {
    kind: 'study',
    label: 'Study path',
    plural: 'Study paths',
    approvalLead: 'Approve the study plan. Any enrolment, payment or sign-up is approved separately.',
    handoffText: 'Open the study resource. Any enrolment or payment is your separate call.',
    openActionLabel: 'Open study path',
    markMovedLabel: 'I started this study path',
  },
  person: {
    kind: 'person',
    label: 'Person',
    plural: 'People',
    approvalLead: 'Approve the exact message and recipient. You send it.',
    handoffText: 'Open the public profile. You send your message.',
    openActionLabel: 'Open public profile',
    markMovedLabel: 'I sent this message',
  },
  skill: {
    kind: 'skill',
    label: 'Skill',
    plural: 'Skills',
    approvalLead: 'Approve adding this skill to your own plan. Nothing is sent.',
    handoffText: 'Approved for your own plan. Nothing is sent.',
    openActionLabel: 'Keep in my plan',
    markMovedLabel: 'I added this skill to my plan',
  },
};

export type DirectionMove = Move & {
  organisationName: string | null;
  location: string | null;
  remote: 'remote' | 'hybrid' | 'onsite' | 'unknown';
  region: string | null;
  linkUrl: string | null;
  likelyStale: boolean;
  fitReasons: ReadonlyArray<string>;
  gaps: ReadonlyArray<string>;
  requiredLanguages: ReadonlyArray<string>;
  needsCityCheck: boolean;
  needsWorkRightsCheck: boolean;
  needsLanguageCheck: boolean;
  trace?: ScoreTrace;
  matchRow?: MatchRow;
  derived?: boolean;
};

export type FlaggedMove = {
  id: string;
  kind: DestinationKind;
  title: string;
  organisation: string | null;
  reason: string;
  checkedAt: string;
  postedAt: string | null;
  move: DirectionMove;
};

export type PackField = {
  id: string;
  label: string;
  copyLabel: string;
  text: string;
};

export type MovePack = {
  moveId: string;
  kind: DestinationKind;
  fields: ReadonlyArray<PackField>;
  checklist: ReadonlyArray<string>;
  researchFacts: ReadonlyArray<string>;
  unchecked: ReadonlyArray<string>;
  gaps: ReadonlyArray<string>;
};

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'] as const;
const DAY_MS = 86_400_000;

export function formatShortDate(iso: string | null): string {
  if (!iso) return 'Unknown';
  const t = Date.parse(iso);
  if (!Number.isFinite(t)) return 'Unknown';
  const d = new Date(t);
  return `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]} ${d.getUTCFullYear()}`;
}

export function postedDateText(postedAt: string | null): string {
  return postedAt ? `Posted: ${formatShortDate(postedAt)}` : 'Posted: Unknown';
}

export function checkedDateText(checkedAt: string): string {
  return `checked ${formatShortDate(checkedAt)}`;
}

export function daysBetween(iso: string, ref: Date): number {
  const t = Date.parse(iso);
  if (!Number.isFinite(t)) return 9999;
  return Math.max(0, Math.floor((ref.getTime() - t) / DAY_MS));
}

export function isLikelyStalePosted(postedAt: string | null, checkedAt: string, now = new Date()): boolean {
  if (!postedAt) return false;
  const checkedMs = Date.parse(checkedAt);
  const ref = Number.isFinite(checkedMs) && checkedMs > now.getTime() ? new Date(checkedMs) : now;
  return daysBetween(postedAt, ref) >= LIKELY_STALE_POSTED_DAYS;
}

export function isPoolDataStale(checkedAt: string, now = new Date()): boolean {
  return daysBetween(checkedAt, now) > STALE_DAYS;
}

export function dwellSummary(postedAt: string | null, checkedAt: string, now = new Date()): string {
  const checked = checkedDateText(checkedAt);
  if (!postedAt) return `Posted: Unknown · ${checked}`;
  const checkedMs = Date.parse(checkedAt);
  const ref = Number.isFinite(checkedMs) && checkedMs > now.getTime() ? new Date(checkedMs) : now;
  const days = daysBetween(postedAt, ref);
  const age = days === 0 ? 'today' : days === 1 ? '1 day ago' : `${days} days ago`;
  return `Posted ${age} · ${checked}`;
}

export function buildDirectionSummary(description: string, understood: Understood | null): { sentence: string; wordsSummary: string } {
  const phrases = typedPhrases(description);
  const roleLabel = understood?.roles[0]
    ? understood.roles[0].replace(/-/g, ' ')
    : phrases[0] ?? 'Focused engineering work';
  const lead = roleLabel.charAt(0).toUpperCase() + roleLabel.slice(1);
  const target = understood?.goal[0]
    ? understood.goal[0].replace(/-/g, ' ')
    : phrases[1] ?? (understood?.skills[0] ?? 'durable systems');
  const sentence = phrases.length === 0 && !understood
    ? 'Your next step from what you described'
    : `${lead} work, toward ${target.toLowerCase()}`;
  const wordsSummary = phrases.length > 0
    ? `From your words: ${phrases.slice(0, 4).join(', ')}.`
    : 'From your description in this tab.';
  return { sentence, wordsSummary };
}

const displayCompany = (c: string) =>
  /^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(c) ? c.split('-').map(w => w.charAt(0).toUpperCase() + w.slice(1)).join(' ') : c;

const WHY: ReadonlyArray<[RegExp, (m: RegExpMatchArray) => string]> = [
  [/^Title matches what you do: (.+)$/, m => `${m[1]} role`],
  [/^General software engineering title$/, () => 'general software role'],
  [/^Tagged with: (.+)$/, m => `uses ${m[1]}`],
  [/^Toward your goal: (.+)$/, m => `moves you toward ${m[1]}`],
  [/^One level above yours \((.+)\)$/, m => `a step up to ${m[1]}`],
  [/^At a company on your list$/, () => 'at a company you named'],
  [/^Matches an interest you named$/, () => 'matches an interest you named'],
  [/^In an industry you named: (.+)$/, m => `in ${(m[1] ?? '').toLowerCase()}`],
];

const whyLine = (reasons: ReadonlyArray<string>): string => {
  const parts = reasons.flatMap(r => WHY.flatMap(([re, say]) => { const m = r.match(re); return m ? [say(m)] : []; })).slice(0, 3);
  const text = parts.length ? parts.join(', ') : 'close to what you described';
  return `${text.charAt(0).toUpperCase()}${text.slice(1)}.`;
};

const listingReason = (row: MatchRow): string => {
  const base = row.summary?.trim() || whyLine(row.reasons);
  return base.endsWith('.') ? base : `${base}.`;
};

const listingGaps = (row: MatchRow): string[] => {
  const gaps: string[] = [];
  for (const r of row.reasons) {
    if (r.startsWith('One level above')) gaps.push(r);
    else if (r.startsWith('Location not confirmed')) gaps.push('Confirm location and work arrangement on the live posting.');
    else if (r.startsWith('Remote policy not stated')) gaps.push('Remote or hybrid policy is not stated in the posting facts.');
    else if (r.startsWith('Status unknown')) gaps.push('Posting status is unknown; verify that it is still open.');
    else if (r.startsWith('Title points to a different specialty')) gaps.push('Title points to an adjacent specialty; bridge it with concrete examples.');
  }
  if (gaps.length === 0) gaps.push('Check domain specifics and team scope directly on the employer page.');
  return gaps;
};

const needsSwedish = (title: string): boolean => /\b(?:utvecklare|ingenjör|arkitekt|svenska)\b/i.test(title);

function listingMoveOf(row: MatchRow, raw: PublicRow | undefined, now: Date): DirectionMove {
  const postedAt = raw?.posted_at ?? null;
  const checkedAt = raw?.status_checked_at ?? row.lastChecked;
  const likelyStale = isLikelyStalePosted(postedAt, checkedAt, now);
  const company = displayCompany(row.company);
  const reqLangs = needsSwedish(row.title) ? ['Swedish'] : [];
  const fitReasons = row.reasons.filter(r => !FACT.test(r)).slice(0, 4);
  return {
    id: row.id,
    kind: 'listing',
    title: row.title,
    organisation: company,
    organisationName: company,
    url: row.url,
    linkUrl: row.url,
    source: raw?.source ?? 'public-pool',
    postedAt,
    checkedAt,
    location: row.location,
    remote: row.remote,
    region: row.region,
    likelyStale,
    reason: listingReason(row),
    fitReasons: fitReasons.length > 0 ? fitReasons : [listingReason(row)],
    gaps: listingGaps(row),
    requiredLanguages: reqLangs,
    needsCityCheck: row.remote === 'onsite',
    needsWorkRightsCheck: row.region !== null && row.region !== 'remote-anywhere' && raw?.visa_sponsorship !== true,
    needsLanguageCheck: reqLangs.length > 0,
    trace: row.trace,
    matchRow: row,
  };
}

function bundledNonListingMoves(description: string, checkedAt: string, now: Date): DirectionMove[] {
  const phrases = typedPhrases(description);
  const focus = phrases[0] ?? 'systems engineering';
  const nextFocus = phrases[1] ?? 'distributed storage';
  const checkedIso = checkedAt || now.toISOString();

  const items: DirectionMove[] = [
    {
      id: 'project:open-storage-engine',
      kind: 'project',
      title: `Open-source ${nextFocus.toLowerCase()} contribution`,
      organisation: 'Open Systems Collective',
      organisationName: 'Open Systems Collective',
      url: 'https://github.com/topics/distributed-systems',
      linkUrl: 'https://github.com/topics/distributed-systems',
      source: 'bundled-projects',
      postedAt: '2026-11-12',
      checkedAt: checkedIso,
      location: 'Remote',
      remote: 'remote',
      region: 'remote-anywhere',
      likelyStale: isLikelyStalePosted('2026-11-12', checkedIso, now),
      reason: `Builds visible ${focus.toLowerCase()} proof you can cite in any future application.`,
      fitReasons: [
        `Directly applies ${focus} in public code.`,
        'Maintained open-source issue tracker with clear contribution rules.',
      ],
      gaps: ['Confirm the repository licence and maintainer activity before starting a large patch.'],
      requiredLanguages: [],
      needsCityCheck: false,
      needsWorkRightsCheck: false,
      needsLanguageCheck: false,
    },
    {
      id: 'collaboration:architecture-working-group',
      kind: 'collaboration',
      title: `Peer RFC & architecture review group (${focus})`,
      organisation: 'Systems Practice Guild',
      organisationName: 'Systems Practice Guild',
      url: 'https://github.com/topics/architecture',
      linkUrl: 'https://github.com/topics/architecture',
      source: 'bundled-collaborations',
      postedAt: '2026-11-10',
      checkedAt: checkedIso,
      location: 'Remote',
      remote: 'remote',
      region: 'remote-anywhere',
      likelyStale: isLikelyStalePosted('2026-11-10', checkedIso, now),
      reason: `Connects your ${focus.toLowerCase()} work with peers solving adjacent platform problems.`,
      fitReasons: [
        'Low-friction public working group with written design reviews.',
        `Extends your work toward ${nextFocus.toLowerCase()}.`,
      ],
      gaps: ['Confirm scope, time expectations, and ownership terms before committing.'],
      requiredLanguages: [],
      needsCityCheck: false,
      needsWorkRightsCheck: false,
      needsLanguageCheck: false,
    },
    {
      id: 'study:systems-durability-path',
      kind: 'study',
      title: `Study path: ${nextFocus.toLowerCase()} in production`,
      provider: 'Open Engineering Curriculum',
      organisationName: 'Open Engineering Curriculum',
      url: 'https://mitpress.mit.edu/',
      linkUrl: 'https://mitpress.mit.edu/',
      source: 'bundled-study',
      postedAt: '2026-11-01',
      checkedAt: checkedIso,
      location: 'Self-paced',
      remote: 'remote',
      region: 'remote-anywhere',
      likelyStale: isLikelyStalePosted('2026-11-01', checkedIso, now),
      reason: `Strengthens ${nextFocus.toLowerCase()} alongside the ${focus.toLowerCase()} work you already do.`,
      fitReasons: [
        'Self-paced readings and small implementation exercises.',
        'Directly addresses common technical depth questions.',
      ],
      gaps: ['Check publication date and any paid enrolment terms separately before signing up.'],
      requiredLanguages: [],
      needsCityCheck: false,
      needsWorkRightsCheck: false,
      needsLanguageCheck: false,
    },
    {
      id: 'person:platform-maintainers-community',
      kind: 'person',
      title: `Public maintainers working on ${focus.toLowerCase()}`,
      publicProfileUrl: 'https://github.com/explore',
      organisationName: null,
      linkUrl: 'https://github.com/explore',
      source: 'bundled-people',
      postedAt: '2026-11-08',
      checkedAt: checkedIso,
      location: 'Public community',
      remote: 'remote',
      region: 'remote-anywhere',
      likelyStale: isLikelyStalePosted('2026-11-08', checkedIso, now),
      reason: 'Public engineering discussions where warm, work-first introductions start.',
      fitReasons: [
        'Uses public professional profiles and discussions only.',
        'No private contact details are collected or requested.',
      ],
      gaps: ['Verify the person\'s current public role and keep any outreach brief and specific.'],
      requiredLanguages: [],
      needsCityCheck: false,
      needsWorkRightsCheck: false,
      needsLanguageCheck: false,
    },
    {
      id: 'skill:derived-next-capability',
      kind: 'skill',
      title: `Skill to deepen: ${nextFocus}`,
      resources: [
        `Write one small reproducible example combining ${focus} and ${nextFocus}.`,
        'Document trade-offs, failure modes, and benchmark numbers in plain English.',
      ],
      organisationName: null,
      linkUrl: null,
      source: 'derived-in-browser',
      postedAt: null,
      checkedAt: checkedIso,
      location: 'In your own plan',
      remote: 'remote',
      region: 'remote-anywhere',
      likelyStale: false,
      reason: `Derived from your own words to bridge ${focus.toLowerCase()} toward ${nextFocus.toLowerCase()}.`,
      fitReasons: [
        'Built locally from your description with no external source required.',
        'Reusable across job markets and eras.',
      ],
      gaps: ['Verify current demand for this skill against the moves you care about most.'],
      requiredLanguages: [],
      needsCityCheck: false,
      needsWorkRightsCheck: false,
      needsLanguageCheck: false,
      derived: true,
    },
  ];
  return items;
}

export function deriveFallbackMoves(description: string, checkedAt: string, excludeKind?: DestinationKind): DirectionMove[] {
  const phrases = typedPhrases(description);
  const focus = phrases[0] ?? 'your current craft';
  const nextFocus = phrases[1] ?? 'system design';
  const derived: DirectionMove[] = [
    {
      id: 'skill:fallback-core-proof',
      kind: 'skill',
      title: `Deepen ${nextFocus} alongside ${focus}`,
      resources: [
        `Build a small reference project showing ${focus} and ${nextFocus}.`,
        'Keep a plain one-page summary of what you built and why.',
      ],
      organisationName: null,
      linkUrl: null,
      source: 'derived-in-browser',
      postedAt: null,
      checkedAt,
      location: 'In your own plan',
      remote: 'remote',
      region: 'remote-anywhere',
      likelyStale: false,
      reason: 'A concrete next step derived from your own words while this view has no external items.',
      fitReasons: ['Always available offline, even when a market or source is empty or stale.'],
      gaps: ['Pair with a public project or listing when fresh data is available.'],
      requiredLanguages: [],
      needsCityCheck: false,
      needsWorkRightsCheck: false,
      needsLanguageCheck: false,
      derived: true,
    },
    {
      id: 'study:fallback-focused-path',
      kind: 'study',
      title: `Focused study path for ${focus}`,
      provider: 'Self-directed study',
      organisationName: 'Self-directed study',
      url: null,
      linkUrl: null,
      source: 'derived-in-browser',
      postedAt: null,
      checkedAt,
      location: 'Self-paced',
      remote: 'remote',
      region: 'remote-anywhere',
      likelyStale: false,
      reason: `Turns your ${focus.toLowerCase()} background into a structured two-week learning plan.`,
      fitReasons: ['Built in your browser from your description; no account or connector needed.'],
      gaps: ['Check primary documentation dates before relying on older guides.'],
      requiredLanguages: [],
      needsCityCheck: false,
      needsWorkRightsCheck: false,
      needsLanguageCheck: false,
      derived: true,
    },
  ];
  return derived.filter(m => m.kind !== excludeKind);
}

function connectorMoveToDirectionMove(move: Move, now: Date): DirectionMove {
  const org = 'organisation' in move ? move.organisation : 'provider' in move ? move.provider : null;
  const linkUrl = 'url' in move ? move.url : 'publicProfileUrl' in move ? move.publicProfileUrl : null;
  return {
    ...move,
    organisationName: org,
    location: null,
    remote: 'unknown',
    region: null,
    linkUrl,
    likelyStale: isLikelyStalePosted(move.postedAt, move.checkedAt, now),
    fitReasons: [move.reason],
    gaps: ['Verify details directly at the linked source.'],
    requiredLanguages: [],
    needsCityCheck: false,
    needsWorkRightsCheck: false,
    needsLanguageCheck: false,
  };
}

export type BuildDirectionOptions = {
  description: string;
  pastedTarget?: string;
  pool: PublicPool;
  aboutMe: AboutMe;
  trackedRecords: ReadonlyArray<TrackedMoveRecord>;
  keptFlaggedIds: ReadonlySet<string>;
  droppedFlaggedIds: ReadonlySet<string>;
  registry?: ConnectorRegistry;
  disabledBundledKinds?: ReadonlySet<DestinationKind>;
  emptyMarket?: boolean;
  now?: Date;
};

export type DirectionPlan = {
  directionSentence: string;
  wordsSummary: string;
  checkedAt: string;
  poolStale: boolean;
  marketUsable: boolean;
  moves: ReadonlyArray<DirectionMove>;
  flagged: ReadonlyArray<FlaggedMove>;
  alternatives: ReadonlyArray<DirectionMove>;
  unavailableConnectors: ReadonlyArray<{ id: string; label: string; reason: string }>;
  matchResult: MatchResult | null;
};

function pastedMoveFromText(pastedTarget: string, checkedAt: string): DirectionMove | null {
  const trimmed = pastedTarget.trim();
  if (!trimmed) return null;
  const urlMatch = trimmed.match(/https?:\/\/\S+/);
  const url = urlMatch ? urlMatch[0] : null;
  const title = url ? `Pasted target (${new URL(url).hostname})` : trimmed.slice(0, 72);
  return {
    id: `listing:pasted-${title.toLowerCase().replace(/[^a-z0-9]+/g, '-').slice(0, 32)}`,
    kind: 'listing',
    title,
    organisation: url ? new URL(url).hostname : 'Pasted listing',
    organisationName: url ? new URL(url).hostname : 'Pasted listing',
    url: url ?? 'https://example.com',
    linkUrl: url,
    source: 'pasted-by-person',
    postedAt: null,
    checkedAt,
    location: null,
    remote: 'unknown',
    region: null,
    likelyStale: false,
    reason: 'Added directly from the link or text you pasted.',
    fitReasons: ['Directly chosen by you from a link or description.'],
    gaps: ['Posted date and status were not fetched automatically; verify them on the page.'],
    requiredLanguages: [],
    needsCityCheck: false,
    needsWorkRightsCheck: false,
    needsLanguageCheck: false,
  };
}

export function buildDirectionPlan(opts: BuildDirectionOptions): DirectionPlan {
  const now = opts.now ?? new Date();
  const registry = opts.registry ?? defaultConnectorRegistry;
  const disabled = opts.disabledBundledKinds ?? new Set<DestinationKind>();
  const checkedAt = opts.pool.checkedRange.to;
  const poolStale = isPoolDataStale(checkedAt, now);

  const rawById = new Map<string, PublicRow>();
  for (const r of opts.pool.rows) rawById.set(r.id, r);

  const profile: MatchProfile = {
    description: opts.description,
    cities: opts.aboutMe.cities,
    needsSponsorship: opts.aboutMe.needsSponsorship,
    workAuthorizedIn: opts.aboutMe.workAuthorizedIn,
  };

  let matchResult: MatchResult | null = null;
  let understood: Understood | null = null;
  const listingMoves: DirectionMove[] = [];
  const flagged: FlaggedMove[] = [];

  if (!opts.emptyMarket && !disabled.has('listing') && opts.pool.rows.length > 0) {
    const res = match(profile, opts.pool, { limit: opts.pool.rows.length, now });
    if (res.isOk()) {
      matchResult = res.value;
      understood = res.value.understood;
      const ranked = [...res.value.groups.fitsNow, ...res.value.groups.stepTowardGoal, ...res.value.groups.stretch];
      for (const row of ranked) {
        listingMoves.push(listingMoveOf(row, rawById.get(row.id), now));
      }
      for (const h of res.value.hidden) {
        if (opts.droppedFlaggedIds.has(h.id)) continue;
        const raw = rawById.get(h.id);
        const hChecked = raw?.status_checked_at ?? checkedAt;
        const hPosted = raw?.posted_at ?? null;
        const company = displayCompany(h.company);
        const move: DirectionMove = {
          id: h.id,
          kind: 'listing',
          title: h.title,
          organisation: company,
          organisationName: company,
          url: h.url,
          linkUrl: h.url,
          source: raw?.source ?? 'public-pool',
          postedAt: hPosted,
          checkedAt: hChecked,
          location: raw?.location ?? null,
          remote: raw?.remote ?? 'unknown',
          region: raw?.region ?? null,
          likelyStale: isLikelyStalePosted(hPosted, hChecked, now),
          reason: h.detail,
          fitReasons: [h.detail],
          gaps: [h.detail],
          requiredLanguages: [],
          needsCityCheck: raw?.remote === 'onsite',
          needsWorkRightsCheck: h.reason === 'no-sponsorship',
          needsLanguageCheck: false,
        };
        if (opts.keptFlaggedIds.has(h.id)) {
          listingMoves.push(move);
        } else {
          flagged.push({
            id: h.id,
            kind: 'listing',
            title: h.title,
            organisation: company,
            reason: h.detail,
            checkedAt: hChecked,
            postedAt: hPosted,
            move,
          });
        }
      }
    }
  }

  // Demote likely-stale listings below fresher comparable listings (KD-16)
  listingMoves.sort((a, b) => Number(a.likelyStale) - Number(b.likelyStale));

  const pasted = opts.pastedTarget ? pastedMoveFromText(opts.pastedTarget, checkedAt) : null;
  if (pasted && !disabled.has('listing')) listingMoves.unshift(pasted);

  const nonListings = opts.emptyMarket
    ? []
    : bundledNonListingMoves(opts.description, checkedAt, now).filter(m => !disabled.has(m.kind));

  const collected = registry.collectMoves(opts.description);
  const connectorMoves = collected.moves.map(m => connectorMoveToDirectionMove(m, now));

  const combinedRaw = [...listingMoves, ...nonListings, ...connectorMoves];

  // Screen language requirements and one-active-move-per-organisation rule (KD-17)
  const trackedOrgs = new Set(
    opts.trackedRecords
      .filter(r => r.outcome !== 'declined' && r.outcome !== 'captured' && r.organisation)
      .map(r => r.organisation!.trim().toLowerCase()),
  );
  const seenActiveOrgs = new Set<string>(trackedOrgs);
  const userLangs = new Set(opts.aboutMe.languages.map(l => l.trim().toLowerCase()).filter(Boolean));
  const activeMoves: DirectionMove[] = [];

  for (const m of combinedRaw) {
    if (opts.droppedFlaggedIds.has(m.id)) continue;

    // Language screening when user has stated their languages
    if (userLangs.size > 0 && m.requiredLanguages.length > 0) {
      const missing = m.requiredLanguages.filter(lang => !userLangs.has(lang.toLowerCase()));
      if (missing.length > 0 && !opts.keptFlaggedIds.has(m.id)) {
        flagged.push({
          id: m.id,
          kind: m.kind,
          title: m.title,
          organisation: m.organisationName,
          reason: `Needs your decision: required language missing (${missing.join(', ')})`,
          checkedAt: m.checkedAt,
          postedAt: m.postedAt,
          move: m,
        });
        continue;
      }
    }

    // One active move per organisation by default (KD-17)
    const orgKey = m.organisationName?.trim().toLowerCase() ?? '';
    if (orgKey && seenActiveOrgs.has(orgKey) && !opts.keptFlaggedIds.has(m.id)) {
      flagged.push({
        id: m.id,
        kind: m.kind,
        title: m.title,
        organisation: m.organisationName,
        reason: `Needs your decision: second active move at ${m.organisationName}`,
        checkedAt: m.checkedAt,
        postedAt: m.postedAt,
        move: m,
      });
      continue;
    }

    if (orgKey) seenActiveOrgs.add(orgKey);
    activeMoves.push(m);
  }

  // Mix top moves across kinds so "All" shows a balanced mixed list first
  const byKind = new Map<DestinationKind, DirectionMove[]>();
  for (const k of DESTINATION_KINDS) byKind.set(k, []);
  for (const m of activeMoves) byKind.get(m.kind)!.push(m);

  const mixed: DirectionMove[] = [];
  const primaryListings = byKind.get('listing')!;
  if (primaryListings[0]) mixed.push(primaryListings[0]);
  for (const k of ['project', 'study', 'collaboration', 'person', 'skill'] as const) {
    const first = byKind.get(k)![0];
    if (first) mixed.push(first);
  }
  const seenMixed = new Set(mixed.map(m => m.id));
  for (const m of activeMoves) {
    if (!seenMixed.has(m.id)) mixed.push(m);
  }

  const { sentence, wordsSummary } = buildDirectionSummary(opts.description, understood);
  const marketUsable = !opts.emptyMarket && mixed.length > 0;
  const alternatives = deriveFallbackMoves(opts.description, checkedAt);

  return {
    directionSentence: sentence,
    wordsSummary,
    checkedAt,
    poolStale,
    marketUsable,
    moves: mixed,
    flagged,
    alternatives,
    unavailableConnectors: collected.unavailable,
    matchResult,
  };
}

export function buildMovePack(
  move: DirectionMove,
  description: string,
  userNote: string,
  registry: ConnectorRegistry = defaultConnectorRegistry,
): MovePack {
  const research = registry.researchMove(move);
  const phrases = typedPhrases(description);

  if (move.kind === 'listing' && move.matchRow) {
    const outline = buildCvOutline(description, move.matchRow);
    const applyPack = buildApplyPack(move.matchRow);
    const points = outline.emphasize.length > 0 ? outline.emphasize : phrases.slice(0, 4);
    const leadText = outline.lead || `Lead with your ${points.slice(0, 2).join(' and ') || 'relevant'} work.`;
    const answersText = userNote.trim()
      ? userNote
      : `Relevant work: ${points.join(', ') || 'see description'}.\nWhy this move: ${move.reason}`;
    return {
      moveId: move.id,
      kind: move.kind,
      fields: [
        { id: 'lead', label: 'Lead summary', copyLabel: 'Copy lead summary', text: leadText },
        { id: 'points', label: 'CV emphasis', copyLabel: 'Copy CV emphasis', text: points.join('\n') },
        { id: 'answers', label: 'Notes from your words', copyLabel: 'Copy notes from your words', text: answersText },
        { id: 'checklist', label: 'Checklist', copyLabel: 'Copy checklist', text: applyPack.checklist.join('\n') },
      ],
      checklist: applyPack.checklist,
      researchFacts: research.facts,
      unchecked: research.unchecked,
      gaps: move.gaps,
    };
  }

  const keyPoints = (phrases.length > 0 ? phrases.slice(0, 4) : move.fitReasons.slice(0, 3)).join('\n');
  const draftLabel = move.kind === 'study'
    ? 'Study plan'
    : move.kind === 'skill'
      ? 'Skill plan'
      : move.kind === 'project'
        ? 'Contribution note'
        : 'Draft message';
  const defaultDraft = userNote.trim()
    ? userNote
    : move.kind === 'skill' && 'resources' in move
      ? move.resources.join('\n')
      : `Background: ${phrases.slice(0, 3).join(', ') || 'my recent work'}.\nNext step for ${move.title}: ${move.reason}`;
  const checklist = move.kind === 'study'
    ? ['Check the publication or revision date.', 'Confirm cost, enrolment or sign-up terms separately.', 'Keep notes on one concrete project you build.']
    : move.kind === 'skill'
      ? ['Write one concrete deliverable for this skill.', 'Set a small review date.', 'Keep your notes local.']
      : ['Verify the source is still active.', 'Review your wording so every claim is your own.', 'Send or start it yourself when ready.'];

  return {
    moveId: move.id,
    kind: move.kind,
    fields: [
      { id: 'draft', label: draftLabel, copyLabel: `Copy ${draftLabel.toLowerCase()}`, text: defaultDraft },
      { id: 'points', label: 'Key points', copyLabel: 'Copy key points', text: keyPoints },
      { id: 'checklist', label: 'Checklist', copyLabel: 'Copy checklist', text: checklist.join('\n') },
    ],
    checklist,
    researchFacts: research.facts,
    unchecked: research.unchecked,
    gaps: move.gaps,
  };
}

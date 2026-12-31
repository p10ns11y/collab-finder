import { STALE_DAYS, type PublicPool, type PublicRow } from '../../../packages/core/src/index.ts';
import type { ListingMove, Move, SkillMove, StudyMove } from './direction-machine.ts';

export type LocalPoint = {
  destinations: number;
  marketUsable: boolean;
  moves: ReadonlyArray<Move>;
};

const day = (now: Date): string => now.toISOString().slice(0, 10);

const ageDays = (checkedTo: string, now: Date): number =>
  Math.floor((now.getTime() - Date.parse(checkedTo)) / 864e5);

export const marketUsable = (pool: PublicPool | null, now: Date): boolean => {
  if (!pool || pool.rows.length === 0) return false;
  return ageDays(pool.checkedRange.to, now) <= STALE_DAYS;
};

export const listingFromRow = (row: PublicRow): ListingMove => ({
  kind: 'listing',
  id: row.id,
  title: row.title,
  source: row.source,
  postedAt: row.posted_at,
  checkedAt: row.status_checked_at,
  reason: 'Listed in the bundled public pool.',
  organisation: row.company,
  url: row.url,
});

export const listingMoves = (pool: PublicPool): ReadonlyArray<ListingMove> =>
  pool.rows.filter(row => row.status !== 'closed').map(listingFromRow);

const clip = (text: string): string => {
  const trimmed = text.trim();
  return trimmed.length > 80 ? trimmed.slice(0, 80) : trimmed;
};

export const derivedMoves = (description: string, checkedAt: string): ReadonlyArray<Move> => {
  const words = clip(description) || 'the work you described';
  const skill: SkillMove = {
    kind: 'skill',
    id: 'skill-from-words',
    title: `Practise a skill named in: ${words}`,
    source: 'local',
    postedAt: null,
    checkedAt,
    reason: 'Derived from your own words because no extra source is connected.',
    resources: [],
  };
  const study: StudyMove = {
    kind: 'study',
    id: 'study-from-words',
    title: `Study path from: ${words}`,
    source: 'local',
    postedAt: null,
    checkedAt,
    reason: 'A study path from your own words when the market is empty or stale.',
    provider: null,
    url: null,
  };
  return [skill, study];
};

export const pointWithoutConnectors = (input: {
  description: string;
  pool: PublicPool | null;
  local?: ReadonlyArray<Move>;
  now?: Date;
}): LocalPoint => {
  const now = input.now ?? new Date();
  const checkedAt = input.pool?.checkedRange.to ?? day(now);
  const local = input.local ?? [];
  const usable = marketUsable(input.pool, now);
  if (!usable) {
    const moves = [...derivedMoves(input.description, day(now)), ...local.filter(move => move.kind === 'skill' || move.kind === 'study')];
    return { destinations: 0, marketUsable: false, moves };
  }
  const listings = input.pool ? listingMoves(input.pool) : [];
  const extras = local.filter(move => move.kind !== 'listing');
  const moves = [...listings, ...extras];
  return { destinations: moves.length, marketUsable: moves.length > 0, moves };
};

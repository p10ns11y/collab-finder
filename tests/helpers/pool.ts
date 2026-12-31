import type { PublicPool, PublicRow } from '../../packages/core/src/schema.ts';

export const NOW = new Date('2026-11-19T20:00:00Z');

export const row = (over: Partial<PublicRow> = {}): PublicRow => ({
  id: 'ashby:1',
  source: 'ashby',
  company: 'Northwind',
  title: 'Senior Backend Engineer',
  url: 'https://jobs.example.com/1',
  location: null,
  remote: 'remote',
  region: 'SE',
  role_tags: ['backend'],
  seniority: 'senior',
  posted_at: null,
  status: 'open',
  status_checked_at: '2026-11-18T08:00:00Z',
  ...over,
});

export const poolOf = (rows: ReadonlyArray<PublicRow> = [row()]): PublicPool => ({
  version: 'liturgy',
  checkedRange: { from: '2026-11-01', to: '2026-11-18' },
  rows: [...rows],
});

export const PROFILE = {
  description: 'Senior backend engineer working on Go and Postgres, distributed systems',
};

import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { MatchRow } from '../../../packages/core/src/index.ts';
import {
  APPLY_SEND_NOTICE,
  buildApplyPack,
  buildCvOutline,
  FACT,
} from '../src/page-tools.ts';

const row = (over: Partial<MatchRow> = {}): MatchRow => ({
  id: 'ashby:1', title: 'Senior Backend Engineer', company: 'pixel-labs',
  url: 'https://jobs.example.com/ashby/1', location: 'Stockholm', region: 'SE',
  remote: 'remote', seniority: 'senior', status: 'open', lastChecked: '2026-11-20T06:00:00Z',
  ageDays: 5, stale: false, tier: 0, relevance: 10, score: 80,
  reasons: ['Title matches what you do: backend', 'Tagged with: Go'], alsoIds: [],
  trace: { steps: [{ factor: 'title', points: 80, detail: 'Title matches: backend' }], raw: 80, rounding: 0, shown: 80 }, ...over,
});

test('buildCvOutline leads with phrases the person typed, posting hits first, never generic words or posting facts', () => {
  const reasons = ['Title matches what you do: distributed', 'Level fits: senior', 'Region: US (Austin, TX)', 'Open when last checked (2026-11-19)'];
  const outline = buildCvOutline('Senior backend engineer with Go and Postgres, distributed systems, 8 years', row({ title: 'Distributed Systems Engineer', reasons }));
  assert.equal(outline.roleId, 'ashby:1');
  assert.deepEqual(outline.emphasize, ['Distributed systems', 'Backend', 'Go', 'Postgres']);
  assert.equal(outline.lead, 'Open with your distributed systems and backend work, then show Go and Postgres.');
  assert.match(outline.notice, /not a submitted CV/);
  assert.doesNotMatch(outline.notice, /sent a CV|applied/i);
});

test('outline property: 1 to 5 lines, none a lone generic word, a fact, or a place', () => {
  const GENERIC = /^(senior|staff|engineer|developer|software|years|experience)$/i;
  for (const description of ['Senior backend engineer, Go and Postgres, distributed systems', 'Staff platform engineer in Stockholm, Sweden, Kubernetes, Terraform, Go, Rust, AWS and GCP',
    'Machine learning engineer working on LLM inference', 'Senior engineer who writes TypeScript and Python every day', 'Senior full-stack engineer, TypeScript and React, 8 years']) {
    const { emphasize } = buildCvOutline(description, row());
    assert.ok(emphasize.length >= 1 && emphasize.length <= 5, description);
    assert.ok(emphasize.every(line => !GENERIC.test(line) && !FACT.test(line) && !/Stockholm|Sweden/.test(line)), `${description}: ${emphasize.join(' | ')}`);
  }
});

test('the apply pack keeps posting facts out of its reasons', () => {
  const pack = buildApplyPack(row({ reasons: ['Title matches what you do: backend', 'Level fits: senior', 'Region: SE (Stockholm)', 'Open when last checked (2026-11-20)'] }));
  assert.deepEqual(pack.reasons, ['Title matches what you do: backend']);
});

test('buildApplyPack is public facts plus a checklist and never claims to apply or send', () => {
  const pack = buildApplyPack(row());
  assert.equal(pack.url, 'https://jobs.example.com/ashby/1');
  assert.ok(pack.checklist.every(item => !/(we|this page) (will )?(apply|send)|submitted|applied for you/i.test(item)));
  assert.ok(pack.checklist.some(item => /employer's page/.test(item)));
  assert.equal(pack.notice, APPLY_SEND_NOTICE);
  assert.match(APPLY_SEND_NOTICE, /never applies or sends/);
});

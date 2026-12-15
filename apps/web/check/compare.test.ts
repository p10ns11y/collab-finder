import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  borrowFromCareerOps,
  borrowFromHere,
  harnessClose,
  intro,
  sectionBorrow,
  sectionHarness,
  sectionShare,
  shareLead,
  statusHelp,
  summary,
  workParts,
} from '../src/compare-copy.ts';

const here = (p: string) => new URL(p, import.meta.url);
const read = (p: string) => readFileSync(here(p), 'utf8');
const plain = (md: string) => md.replace(/\[([^\]]+)\]\([^)]+\)/g, '$1');

const banned = (text: string, where: string) => {
  assert.doesNotMatch(text, /\bAI\b/, where);
  assert.doesNotMatch(text, /\bdemo\b/i, where);
  assert.doesNotMatch(text, /\bgate\b/i, where);
  assert.doesNotMatch(text, /shellyxz|verification plugin|side node|mac-mini/i, where);
  assert.doesNotMatch(text, /\bhelper\b/i, where);
  assert.doesNotMatch(text, /\b(he|him|his)\b/i, where);
  assert.doesNotMatch(text, /4 Sep to 5 Nov/, where);
  assert.doesNotMatch(text, /one coding command-line tool/, where);
  assert.doesNotMatch(text, /does not show a formula/, where);
};

test('the comparison doc mirrors the page copy, in order, and the app links to /compare', () => {
  const md = plain(read('../../../docs/COMPARE.md'));
  const app = read('../src/App.tsx');
  const vercel = JSON.parse(read('../vercel.json')) as { rewrites?: Array<{ source: string; destination: string }> };
  const readme = read('../../../README.md');
  banned(md, 'docs');
  assert.match(read('../../../docs/COMPARE.md'), /kanithanj\.ai[^\n]*pre-push-allow/);
  banned(read('../src/compare-copy.ts'), 'copy');
  banned(read('../src/compare.tsx'), 'page');
  assert.equal((app.match(/href="\/compare"/g) ?? []).length, 2);
  assert.match(app, /Compare with career-ops/);
  assert.match(readme, /docs\/COMPARE\.md/);
  assert.equal(vercel.rewrites?.find(rule => rule.source === '/compare')?.destination, '/index.html');

  let cursor = 0;
  const take = (line: string) => {
    const at = md.indexOf(line, cursor);
    assert.ok(at >= cursor, line);
    cursor = at + line.length;
  };
  for (const line of intro) take(line);
  for (const row of statusHelp) {
    take(row.status);
    take(row.text);
  }
  take(sectionBorrow);
  for (const item of borrowFromCareerOps) {
    take(item.title);
    take(`Status: ${item.status}\n`);
    for (const line of item.text) take(line);
  }
  take(sectionShare);
  for (const line of shareLead) take(line);
  for (const item of borrowFromHere) {
    take(item.title);
    take(`Status: ${item.status}\n`);
    for (const line of item.text) take(line);
  }
  take(sectionHarness);
  for (const part of workParts) {
    take(part.title);
    for (const line of part.lead) take(line);
    for (const step of part.steps) {
      take(step.text);
      take(`Why: ${step.why}`);
    }
  }
  for (const line of harnessClose) take(line);
  take(summary[0]);
  take(summary[1]);
  assert.ok(md.indexOf(sectionHarness) > md.indexOf(sectionShare));
  assert.ok(md.indexOf(summary[0]) > md.indexOf(sectionHarness));
});

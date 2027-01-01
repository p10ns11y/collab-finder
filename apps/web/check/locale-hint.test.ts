import { test } from 'node:test';
import assert from 'node:assert/strict';
import { EMPTY_ABOUT_ME } from '../src/tracking-store.ts';
import {
  COUNTRY_QUESTION,
  NEUTRAL_HINT,
  localeFiles,
  localeFromPlace,
  profileIsStale,
  shownHint,
} from '../src/locale-hint.ts';

test('A4: every rendered hint has a measured source and as_of, and hypothesis rows stay unrendered', () => {
  for (const file of localeFiles()) {
    assert.ok(file.as_of);
    for (const hint of file.hints) {
      assert.ok(hint.source.length > 0);
      assert.ok(hint.as_of);
      assert.ok(hint.source.every(item => item.id.startsWith('S') && item.url.startsWith('https://')));
    }
  }
  assert.equal(shownHint('SE', 'listing')?.text, 'Contact the team directly if no ad fits.');
  assert.equal(shownHint('SE', 'listing')?.evidence, 'measured');
  assert.equal(shownHint('US', 'listing')?.text, "Apply on the company's own careers page.");
  assert.equal(shownHint('SE', 'person')?.text, 'Ask someone you worked with for an introduction.');
  assert.equal(shownHint('US', 'person')?.text, 'Ask for a referral before you apply.');
  assert.equal(shownHint('US', 'project'), null);
  assert.equal(shownHint('US', 'study'), null);
  assert.equal(shownHint('US', 'skill'), null);
  const meetup = localeFiles()[0]?.hints.find(hint => hint.text === 'Go to a meetup in your field this month.');
  const posted = localeFiles()[1]?.hints.find(hint => hint.text === 'Post what you built and link it in your application.');
  assert.equal(meetup?.evidence, 'hypothesis');
  assert.equal(posted?.evidence, 'hypothesis');
});

test('locale comes from the place given, and other places stay unknown', () => {
  assert.equal(localeFromPlace('Engineer in Stockholm', EMPTY_ABOUT_ME), 'SE');
  assert.equal(localeFromPlace('Engineer in Austin', EMPTY_ABOUT_ME), 'US');
  assert.equal(localeFromPlace('Engineer in London', EMPTY_ABOUT_ME), null);
  assert.equal(localeFromPlace('Engineer with nine years', EMPTY_ABOUT_ME), null);
  assert.equal(localeFromPlace('Engineer', { ...EMPTY_ABOUT_ME, workAuthorizedIn: ['EU'] }), null);
});

test('A5: shown copy has no codes, rates, or trait lines', () => {
  const lines = [
    NEUTRAL_HINT,
    COUNTRY_QUESTION,
    'Sweden',
    'United States',
    shownHint('SE', 'listing')?.text ?? '',
    shownHint('US', 'listing')?.text ?? '',
    shownHint('SE', 'skill')?.text ?? '',
    shownHint('SE', 'study')?.text ?? '',
  ];
  for (const line of lines) {
    assert.doesNotMatch(line, /\b(?:SE|US|UK|EU)\b/);
    assert.doesNotMatch(line, /%|percent|in Sweden people|TODO|FIXME|lorem/i);
  }
});

test('a profile older than a year is stale', () => {
  assert.equal(profileIsStale('2027-01-01', new Date('2027-06-01T00:00:00Z')), false);
  assert.equal(profileIsStale('2025-01-01', new Date('2027-01-01T00:00:00Z')), true);
});

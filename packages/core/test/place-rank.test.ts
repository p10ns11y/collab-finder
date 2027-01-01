import { test } from 'node:test';
import assert from 'node:assert/strict';
import { keepByPlace, orderByPlace, placePrefsFrom, reachableMove, remoteReachable, type PlaceRow } from '../src/index.ts';

const row = (id: string, location: string, region: string, remote: PlaceRow['remote']): PlaceRow =>
  ({ id, location, region, remote });

const S1_ROWS: ReadonlyArray<PlaceRow> = [
  row('us-remote', 'Remote, US', 'US', 'remote'),
  row('us-austin', 'Austin, TX', 'US', 'hybrid'),
  row('uk-london', 'London, UK', 'UK', 'hybrid'),
  row('eu-berlin', 'Berlin, Germany', 'EU', 'hybrid'),
  row('se-gbg', 'Gothenburg, Sweden', 'SE', 'hybrid'),
  row('se-sthlm', 'Stockholm, Sweden', 'SE', 'hybrid'),
  row('remote-se', 'Remote, Sweden', 'SE', 'remote'),
  row('remote-eu', 'Remote, EU', 'EU', 'remote'),
  row('remote-any', 'Remote', 'remote-anywhere', 'remote'),
];

const stale = new Set(['se-gbg']);

test('S1: Stockholm engineer with EU work rights gets reachable places first and no US-only role first', () => {
  const prefs = placePrefsFrom({
    description: 'Senior software engineer, TypeScript and Rust, nine years building product systems. Stockholm, open to remote.',
    cities: ['Stockholm'],
    workAuthorizedIn: ['EU'],
  });
  assert.ok(prefs.includes('SE'));
  assert.ok(prefs.includes('EU'));
  const ranked = orderByPlace(S1_ROWS, prefs, r => stale.has(r.id));
  const first5 = ranked.slice(0, 5);
  const reachable = first5.filter(r => reachableMove(r, prefs) && (r.region === 'SE' || r.region === 'EU' || r.location?.includes('Sweden')));
  assert.ok(reachable.length >= 3, first5.map(r => r.id).join(','));
  assert.notEqual(ranked[0]?.region, 'US');
  assert.ok(!first5.some(r => r.region === 'US' && r.remote !== 'remote' && ranked[0]?.id === r.id));
  assert.equal(ranked[0]?.region === 'US', false);
});

test('About me place change re-ranks Stockholm ahead of New York and the reverse', () => {
  const rows = [
    row('us-nyc', 'New York, NY', 'US', 'hybrid'),
    row('se-sthlm', 'Stockholm, Sweden', 'SE', 'hybrid'),
    row('eu-berlin', 'Berlin, Germany', 'EU', 'hybrid'),
  ];
  const stockholm = placePrefsFrom({
    description: 'Senior software engineer, TypeScript and Rust, nine years building product systems.',
    cities: ['Stockholm'],
    workAuthorizedIn: ['EU'],
  });
  const nyc = placePrefsFrom({
    description: 'Senior software engineer, TypeScript and Rust, nine years building product systems.',
    cities: ['New York'],
    workAuthorizedIn: ['US'],
  });
  const seFirst = orderByPlace(rows, stockholm, () => false);
  const usFirst = orderByPlace(rows, nyc, () => false);
  assert.equal(seFirst[0]?.id, 'se-sthlm');
  assert.equal(usFirst[0]?.id, 'us-nyc');
  assert.notDeepEqual(seFirst.map(r => r.id), usFirst.map(r => r.id));
});

test('remote roles skip the region filter and remote-from-Sweden stays reachable', () => {
  const prefs = placePrefsFrom({
    description: 'Senior software engineer in Stockholm with EU work rights.',
    cities: ['Stockholm'],
    workAuthorizedIn: ['EU'],
  });
  const remoteSe = row('remote-se', 'Remote, Sweden', 'SE', 'remote');
  const remoteUs = row('us-remote', 'Remote, US', 'US', 'remote');
  const onsiteUs = row('us-austin', 'Austin, TX', 'US', 'hybrid');
  assert.equal(remoteReachable(remoteSe, prefs), true);
  assert.equal(reachableMove(remoteSe, prefs), true);
  const ranked = orderByPlace([remoteUs, onsiteUs, remoteSe], prefs, () => false);
  assert.ok(ranked.some(r => r.id === 'remote-se'));
  assert.ok(ranked.some(r => r.id === 'us-remote'));
  assert.ok(ranked.some(r => r.id === 'us-austin'));
  assert.equal(ranked[0]?.id, 'remote-se');
  assert.ok(ranked.findIndex(r => r.id === 'remote-se') < ranked.findIndex(r => r.id === 'us-remote'));
  assert.ok(ranked.findIndex(r => r.id === 'remote-se') < ranked.findIndex(r => r.id === 'us-austin'));
});

test('keepByPlace returns jobs outside the chosen place with a count', () => {
  const prefs = placePrefsFrom({
    description: 'Senior software engineer in Stockholm with EU work rights.',
    cities: ['Stockholm'],
    workAuthorizedIn: ['EU'],
  });
  const split = keepByPlace(S1_ROWS, prefs);
  assert.ok(split.outsideCount >= 2);
  assert.equal(split.outsideCount, split.outside.length);
  assert.ok(split.outside.some(r => r.id === 'us-austin'));
  assert.ok(split.outside.some(r => r.id === 'uk-london'));
  assert.ok(split.kept.some(r => r.id === 'se-sthlm'));
  assert.ok(split.kept.every(r => r.remote === 'remote' || r.region === 'SE' || r.region === 'EU'));
  const ranked = orderByPlace(S1_ROWS, prefs, () => false);
  assert.equal(ranked.length, S1_ROWS.length);
  assert.ok(ranked.some(r => r.id === 'us-austin'));
  assert.ok(ranked.findIndex(r => r.id === 'se-sthlm') < ranked.findIndex(r => r.id === 'us-austin'));
});

test('remote with unknown region stays listed and is not fully reachable', () => {
  const prefs = placePrefsFrom({
    description: 'Senior software engineer in Stockholm with EU work rights.',
    cities: ['Stockholm'],
    workAuthorizedIn: ['EU'],
  });
  const unknownRemote: PlaceRow = { id: 'remote-unknown', location: 'Remote', region: null, remote: 'remote' };
  const remoteSe = row('remote-se', 'Remote, Sweden', 'SE', 'remote');
  assert.equal(remoteReachable(unknownRemote, prefs), false);
  assert.equal(reachableMove(unknownRemote, prefs), false);
  const ranked = orderByPlace([unknownRemote, remoteSe], prefs, () => false);
  assert.ok(ranked.some(r => r.id === 'remote-unknown'));
  assert.equal(ranked[0]?.id, 'remote-se');
  assert.ok(ranked.findIndex(r => r.id === 'remote-se') < ranked.findIndex(r => r.id === 'remote-unknown'));
});

test('staleness is the tiebreak inside the same place tier', () => {
  const prefs = placePrefsFrom({ description: 'Senior software engineer in Stockholm.', cities: ['Stockholm'], workAuthorizedIn: ['SE'] });
  const rows = [
    row('old-sthlm', 'Stockholm, Sweden', 'SE', 'hybrid'),
    row('fresh-sthlm', 'Stockholm, Sweden', 'SE', 'hybrid'),
  ];
  const ranked = orderByPlace(rows, prefs, r => r.id === 'old-sthlm');
  assert.deepEqual(ranked.map(r => r.id), ['fresh-sthlm', 'old-sthlm']);
});

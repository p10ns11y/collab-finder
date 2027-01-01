import { test } from 'node:test';
import assert from 'node:assert/strict';
import { orderByPlace, placePrefsFrom, reachableMove, remoteReachable, type PlaceRow } from '../src/index.ts';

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
  assert.equal(ranked.some(r => r.id === 'us-austin'), false);
  assert.equal(ranked[0]?.id, 'remote-se');
  assert.ok(ranked.findIndex(r => r.id === 'remote-se') < ranked.findIndex(r => r.id === 'us-remote'));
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

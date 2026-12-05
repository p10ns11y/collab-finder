import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { APPROVAL_NAMESPACE } from '../src/ledger.ts';
import { approvalRecord, CURRENT_ALG, keyRecord, keyRecordAlgs, LEGACY_ALG, parseAlg, recordAlg, SIGNATURE_ALGS, verifySigned } from '../src/approval-sig.ts';

const dir = mkdtempSync(path.join(tmpdir(), 'cf-alg-'));
process.on('exit', () => rmSync(dir, { recursive: true, force: true }));
const keygen = (name: string, ...type: string[]): string => {
  const file = path.join(dir, name);
  assert.equal(spawnSync('ssh-keygen', ['-t', ...type, '-f', file, '-N', '', '-q']).status, 0);
  return file;
};
const owner = keygen('owner', 'ed25519');
const other = keygen('other', 'ed25519');
const ecdsa = keygen('ecdsa', 'ecdsa', '-b', '384');
const rsa = keygen('rsa', 'rsa', '-b', '2048');
const pub = (key: string): string => readFileSync(`${key}.pub`, 'utf8');
const legacyLine = (key: string): Buffer => Buffer.from(`owner namespaces="${APPROVAL_NAMESPACE}" ${pub(key).trim()}\n`);
const taggedLine = (key: string): Buffer => Buffer.from(`${keyRecord(pub(key), 'owner', APPROVAL_NAMESPACE)}\n`);
const fields = { id: 'b1', postingIds: ['ashby:a1'], approvedBy: 'owner', approvedAt: '2026-11-20T21:00:00Z', expiresAt: '2026-11-27T21:00:00Z', used: false };
let n = 0;
const signed = (body: string, key = owner): string => {
  const file = path.join(dir, `batch-${n++}.json`);
  writeFileSync(file, body);
  assert.equal(spawnSync('ssh-keygen', ['-Y', 'sign', '-f', key, '-n', APPROVAL_NAMESPACE, file]).status, 0);
  return file;
};
const verify = (key: Buffer, file: string) => verifySigned(key, file, 'owner', APPROVAL_NAMESPACE);
const reason = (key: Buffer, file: string) => {
  const v = verify(key, file);
  return v.ok ? 'ok' : v.reason;
};

test('the enum has one live variant and parses exact names only', () => {
  assert.deepEqual(Object.values(SIGNATURE_ALGS), ['ed25519-v1']);
  assert.equal(CURRENT_ALG, 'ed25519-v1');
  assert.equal(LEGACY_ALG, 'ed25519-v1');
  for (const bad of ['ed25519-v2', 'mldsa65-ed25519-v1', 'ED25519-V1', ' ed25519-v1', 'ed25519', '', null, undefined, 1, true, {}, []]) assert.equal(parseAlg(bad), null, String(bad));
  assert.equal(parseAlg('ed25519-v1'), 'ed25519-v1');
});

test('a record with no alg field reads as ed25519-v1 and still verifies against an untagged key line', () => {
  assert.equal(recordAlg(fields), 'ed25519-v1');
  const v = verify(legacyLine(owner), signed(JSON.stringify(fields)));
  assert.ok(v.ok);
  if (v.ok) assert.equal(v.alg, 'ed25519-v1');
  assert.equal(reason(taggedLine(owner), signed(JSON.stringify(fields))), 'ok');
});

test('new records carry alg and verify against tagged and untagged key lines', () => {
  const record = approvalRecord(fields);
  assert.equal(record['alg'], 'ed25519-v1');
  assert.equal(Object.hasOwn(fields, 'alg'), false);
  const tagged = taggedLine(owner).toString();
  assert.match(tagged, / alg=ed25519-v1\n$/);
  assert.doesNotMatch(tagged, /@/);
  const file = signed(JSON.stringify(record));
  const v = verify(taggedLine(owner), file);
  assert.ok(v.ok);
  if (v.ok) assert.equal(v.alg, 'ed25519-v1');
  assert.equal(reason(legacyLine(owner), file), 'ok');
});

test('an unknown or malformed alg in a validly signed record is refused', () => {
  for (const alg of ['ed25519-v2', 'mldsa65-ed25519-v1', 'ED25519-V1', '', null, 1, {}, [], false]) {
    const file = signed(JSON.stringify({ ...fields, alg }));
    assert.equal(reason(legacyLine(owner), file), 'unknown-algorithm', JSON.stringify(alg));
    assert.equal(reason(taggedLine(owner), file), 'unknown-algorithm', JSON.stringify(alg));
  }
});

test('alg is covered by the signature: editing, adding, or stripping it fails verification', () => {
  const file = signed(JSON.stringify(approvalRecord(fields)));
  const original = readFileSync(file, 'utf8');
  const edits = [
    original.replace('ed25519-v1', 'ed25519-v2'),
    original.replace('"alg":"ed25519-v1"', '"alg":"mldsa65-ed25519-v1"'),
    original.replace(',"alg":"ed25519-v1"', ''),
  ];
  for (const edited of edits) {
    assert.notEqual(edited, original);
    writeFileSync(file, edited);
    assert.equal(reason(legacyLine(owner), file), 'signature');
  }
  const legacy = signed(JSON.stringify(fields));
  const raw = readFileSync(legacy, 'utf8');
  writeFileSync(legacy, raw.replace(/}$/, ',"alg":"ed25519-v1"}'));
  assert.equal(reason(legacyLine(owner), legacy), 'signature');
});

test('a key line that is not Ed25519 is refused, never read as ed25519-v1', () => {
  const batch = signed(JSON.stringify(fields), ecdsa);
  assert.equal(reason(legacyLine(ecdsa), batch), 'unknown-algorithm');
  assert.equal(reason(legacyLine(rsa), signed(JSON.stringify(fields), rsa)), 'unknown-algorithm');
  assert.equal(reason(Buffer.concat([legacyLine(owner), legacyLine(ecdsa)]), signed(JSON.stringify(fields))), 'unknown-algorithm');
  assert.equal(reason(Buffer.from(`owner cert-authority,namespaces="${APPROVAL_NAMESPACE}" ${pub(owner).trim()}\n`), signed(JSON.stringify(fields))), 'unknown-algorithm');
  assert.equal(keyRecord(pub(ecdsa), 'owner', APPROVAL_NAMESPACE), null);
  assert.equal(keyRecord(pub(rsa), 'owner', APPROVAL_NAMESPACE), null);
});

test('a key tag naming another or unknown algorithm is refused', () => {
  const base = legacyLine(owner).toString().trim();
  for (const tag of ['alg=mldsa65-ed25519-v1', 'alg=ed25519-v2', 'alg=', 'alg=ED25519-V1']) {
    assert.equal(keyRecordAlgs(`${base} ${tag}\n`), null, tag);
  }
  assert.deepEqual(keyRecordAlgs(`${base} alg=ed25519-v1\n`), ['ed25519-v1']);
  assert.deepEqual(keyRecordAlgs(`# note\n\n${base} note\n`), ['ed25519-v1']);
  assert.equal(keyRecordAlgs('owner ssh-ed25519\n'), null);
  assert.equal(keyRecordAlgs(`owner namespaces="${APPROVAL_NAMESPACE} ${pub(owner).trim()}\n`), null);
  assert.equal(keyRecordAlgs(`owner namespaces="x ssh-rsa y" ${pub(owner).trim()}\n`)?.length, 1);
  assert.equal(keyRecordAlgs('owner nonsense AAAA\n'), null);
});

test('the key type is the token after any options, not a later ssh-ed25519 comment', () => {
  const body = 'AAAA ssh-ed25519 x';
  const webauthn = 'webauthn-sk-ecdsa-sha2-nistp256@openssh.com';
  assert.equal(keyRecordAlgs(`owner ${webauthn} ${body}\n`), null);
  assert.equal(keyRecordAlgs(`owner namespaces="${APPROVAL_NAMESPACE}" ${webauthn} ${body}\n`), null);
  assert.equal(keyRecordAlgs(`owner ssh-ed25519-cert-v01@openssh.com ${body}\n`), null);
  const base = legacyLine(owner).toString().trim();
  assert.deepEqual(keyRecordAlgs(`${base}\n`), ['ed25519-v1']);
  assert.deepEqual(keyRecordAlgs(taggedLine(owner).toString()), ['ed25519-v1']);
  assert.deepEqual(keyRecordAlgs(`owner ${pub(owner).trim()}\n`), ['ed25519-v1']);
});

test('empty key file is missing-key, a wrong Ed25519 key and a non-object record are refused', () => {
  const file = signed(JSON.stringify(fields));
  assert.equal(reason(Buffer.from('# nothing\n'), file), 'missing-key');
  assert.equal(reason(legacyLine(other), file), 'signature');
  assert.equal(reason(legacyLine(owner), path.join(dir, 'absent.json')), 'signature');
  for (const body of ['[]', 'null', '"x"', '7', '{not json']) assert.equal(reason(legacyLine(owner), signed(body)), 'invalid', body);
});

test('verification returns the exact signed bytes it parsed', () => {
  const body = JSON.stringify(approvalRecord(fields));
  const v = verify(taggedLine(owner), signed(body));
  assert.ok(v.ok);
  if (v.ok) assert.equal(v.bytes.toString('utf8'), body);
});

test('verifySigned returns the verified bytes, not bytes re-read afterwards', () => {
  const body = JSON.stringify(approvalRecord(fields));
  const file = signed(body);
  const verified = Buffer.from(body);
  const swapped = Buffer.from(JSON.stringify({ ...approvalRecord(fields), id: 'swapped' }));
  let reads = 0;
  const read = (name: string) => {
    if (name !== file) return readFileSync(name);
    reads += 1;
    return reads === 1 ? verified : swapped;
  };
  const v = verifySigned(taggedLine(owner), file, 'owner', APPROVAL_NAMESPACE, read);
  assert.ok(v.ok);
  if (v.ok) {
    assert.equal(v.bytes.toString('utf8'), body);
    assert.notEqual(v.bytes.equals(swapped), true);
  }
  assert.equal(reads, 1);
});

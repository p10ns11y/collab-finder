import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  BANNED_COPY_PHRASES,
  extractVisibleSourceStrings,
  findBannedPhrases,
  loadCopyAllowlist,
  scanSourceDirectory,
} from './copy-phrases.ts';

const here = (p: string) => fileURLToPath(new URL(p, import.meta.url));

const walk = (dir: string, out: string[] = []): string[] => {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) walk(full, out);
    else out.push(full);
  }
  return out;
};

test('seed copy allowlist entries are valid, non-empty, and documented with reasons', () => {
  const allowlist = loadCopyAllowlist();
  const known = new Set<string>(BANNED_COPY_PHRASES);
  assert.ok(allowlist.length > 0);
  for (const entry of allowlist) {
    assert.ok(known.has(entry.phrase), `unknown phrase in allowlist: ${entry.phrase}`);
    assert.ok(entry.where.length > 0, `empty where list for ${entry.phrase}`);
    assert.ok(entry.reason.trim().length >= 12, `missing reason for ${entry.phrase}`);
  }
});

test('seed copy check over apps/web/src finds no unallowlisted banned phrases', () => {
  const findings = scanSourceDirectory();
  assert.deepEqual(findings, []);
});

test('seed copy matcher catches all 17 phrases whole-word case-insensitively and ignores code, imports, comments and partial words', () => {
  for (const phrase of BANNED_COPY_PHRASES) {
    assert.ok(findBannedPhrases(`Prefix ${phrase.toLowerCase()} suffix.`).includes(phrase), `missed lowercase ${phrase}`);
    assert.ok(findBannedPhrases(`Prefix ${phrase.toUpperCase()} suffix.`).includes(phrase), `missed uppercase ${phrase}`);
  }
  assert.deepEqual(findBannedPhrases('WebMCP tools use connectors, open-source notes and dev0 builds.'), []);

  const sampleTsx = [
    "import { connector } from './debug-fixture.ts';",
    'type InternalState = "needsCheck" | "v0" | "mcp";',
    'export function Sample({ stateKey }: { stateKey: InternalState }) {',
    '  const debugFlag = stateKey === "needsCheck";',
    '  return (',
    '    <div data-testid="connector-debug" className="fixture-v0" title="Normal title">',
    '      <a href="https://github.com/org/collab-finder">Plain link</a>',
    '      <p>{debugFlag ? "Clean copy" : "Still clean"}</p>',
    '    </div>',
    '  );',
    '}',
  ].join('\n');
  const cleanChunks = extractVisibleSourceStrings('Sample.tsx', sampleTsx);
  for (const chunk of cleanChunks) {
    assert.deepEqual(findBannedPhrases(chunk.text), [], `false positive on: ${chunk.text}`);
  }

  const badTsx = [
    'export function Bad() {',
    '  document.title = "Debug view";',
    '  return <button aria-label="Not connected yet">TODO: Scoring details — Not checked: no source connected. Open source ↗</button>;',
    '}',
  ].join('\n');
  const badHits = extractVisibleSourceStrings('Bad.tsx', badTsx).flatMap(c => findBannedPhrases(c.text));
  assert.ok(badHits.includes('debug'));
  assert.ok(badHits.includes('not connected'));
  assert.ok(badHits.includes('no source connected'));
  assert.ok(badHits.includes('Open source'));
  assert.ok(badHits.includes('not checked'));
  assert.ok(badHits.includes('TODO'));
  assert.ok(badHits.includes('Scoring details'));
});

test('seed copy phrase list and allowlist never enter apps/web/src or the built dist bundle', () => {
  const srcFiles = walk(here('../src')).filter(f => /\.(?:ts|tsx)$/.test(f));
  for (const file of srcFiles) {
    const body = readFileSync(file, 'utf8');
    assert.doesNotMatch(body, /copy-phrases|copy-allowlist|\.\.\/check\/|\.\.\/tests\//, file);
  }
  const dist = here('../dist');
  assert.ok(existsSync(dist), 'dist must exist before running bundle check');
  const shipped = walk(dist).filter(f => /\.(?:js|html|css)$/.test(f));
  for (const file of shipped) {
    const body = readFileSync(file, 'utf8');
    assert.doesNotMatch(body, /Scoring details/, `${file} must not ship Scoring details`);
    assert.doesNotMatch(body, /copy-allowlist/, `${file} must not ship copy-allowlist`);
  }
});

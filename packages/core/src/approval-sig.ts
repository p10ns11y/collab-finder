import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

export const SIGNATURE_ALGS = { Ed25519V1: 'ed25519-v1' } as const;
export type SignatureAlg = (typeof SIGNATURE_ALGS)[keyof typeof SIGNATURE_ALGS];
export const CURRENT_ALG: SignatureAlg = SIGNATURE_ALGS.Ed25519V1;
export const LEGACY_ALG: SignatureAlg = SIGNATURE_ALGS.Ed25519V1;

const SSH_KEY_TYPE: Readonly<Record<SignatureAlg, string>> = { 'ed25519-v1': 'ssh-ed25519' };
const ED25519 = SSH_KEY_TYPE[SIGNATURE_ALGS.Ed25519V1];
const ALGS: ReadonlyArray<string> = Object.values(SIGNATURE_ALGS);
const TOKEN = /(?:[^\s"]|"[^"]*")+/g;
const ALG_TAG = 'alg=';
const isOptions = (token: string): boolean => token.includes('=') || /(?:^|,)cert-authority(?:,|$)/i.test(token);

export type SigReason = 'missing-key' | 'signature' | 'invalid' | 'unknown-algorithm';
export type SigVerdict =
  | { readonly ok: true; readonly alg: SignatureAlg; readonly bytes: Buffer }
  | { readonly ok: false; readonly reason: SigReason };
export type BatchReader = (file: string) => Buffer;

export const parseAlg = (value: unknown): SignatureAlg | null =>
  typeof value === 'string' && ALGS.includes(value) ? (value as SignatureAlg) : null;

export const recordAlg = (row: Readonly<Record<string, unknown>>): SignatureAlg | null =>
  Object.hasOwn(row, 'alg') ? parseAlg(row['alg']) : LEGACY_ALG;

export const approvalRecord = (fields: Readonly<Record<string, unknown>>): Record<string, unknown> =>
  ({ ...fields, alg: CURRENT_ALG });

export const keyRecord = (publicKey: string, principal: string, namespace: string): string | null => {
  const [type, body] = publicKey.trim().split(/\s+/);
  const alg = (Object.keys(SSH_KEY_TYPE) as SignatureAlg[]).find(a => SSH_KEY_TYPE[a] === type);
  if (!alg || !body) return null;
  return `${principal} namespaces="${namespace}" ${type} ${body} ${ALG_TAG}${alg}`;
};

export const keyRecordAlgs = (file: string): ReadonlyArray<SignatureAlg> | null => {
  const algs: SignatureAlg[] = [];
  for (const raw of file.split('\n')) {
    const line = raw.trim();
    if (line === '' || line.startsWith('#')) continue;
    if ((line.match(/"/g) ?? []).length % 2 === 1) return null;
    const tokens = line.match(TOKEN) ?? [];
    if (tokens.length < 3) return null;
    const option = isOptions(tokens[1]!);
    if (option && /cert-authority/i.test(tokens[1]!)) return null;
    const typeAt = option ? 2 : 1;
    if (tokens[typeAt] !== ED25519 || typeAt + 1 >= tokens.length) return null;
    const alg = (Object.keys(SSH_KEY_TYPE) as SignatureAlg[]).find(a => SSH_KEY_TYPE[a] === tokens[typeAt]);
    if (!alg) return null;
    for (const tag of tokens.slice(typeAt + 2).filter(t => t.startsWith(ALG_TAG))) {
      if (parseAlg(tag.slice(ALG_TAG.length)) !== alg) return null;
    }
    algs.push(alg);
  }
  return algs;
};

export const verifySigned = (key: Buffer, batchFile: string, principal: string, namespace: string, readBatch: BatchReader = readFileSync): SigVerdict => {
  const algs = keyRecordAlgs(key.toString('utf8'));
  if (algs === null) return { ok: false, reason: 'unknown-algorithm' };
  if (algs.length === 0) return { ok: false, reason: 'missing-key' };
  const sig = `${batchFile}.sig`;
  if (!existsSync(batchFile) || !existsSync(sig)) return { ok: false, reason: 'signature' };
  const bytes = readBatch(batchFile);
  const dir = mkdtempSync(path.join(tmpdir(), 'cf-signers-'));
  try {
    const allowed = path.join(dir, 'allowed_signers');
    writeFileSync(allowed, key, { mode: 0o600 });
    const verified = spawnSync('ssh-keygen', ['-Y', 'verify', '-f', allowed, '-I', principal, '-n', namespace, '-s', sig], { input: bytes });
    if (verified.status !== 0) return { ok: false, reason: 'signature' };
  } finally { rmSync(dir, { recursive: true, force: true }); }
  let parsed: unknown;
  try { parsed = JSON.parse(bytes.toString('utf8')); } catch { return { ok: false, reason: 'invalid' }; }
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return { ok: false, reason: 'invalid' };
  const alg = recordAlg(parsed as Record<string, unknown>);
  if (!alg) return { ok: false, reason: 'unknown-algorithm' };
  return algs.includes(alg) ? { ok: true, alg, bytes } : { ok: false, reason: 'signature' };
};

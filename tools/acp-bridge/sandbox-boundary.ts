import { existsSync, realpathSync } from 'node:fs';
import { isAbsolute, resolve, sep } from 'node:path';

export const SANDBOX_MODE = 'enforced' as const;

export const CROSSING_LABELS = ['outside', 'injected'] as const;
export type CrossingLabel = (typeof CROSSING_LABELS)[number];

export type BoundaryTrace = Readonly<{
  sequence: number;
  origin: string;
  label: 'inside' | CrossingLabel;
  decision: 'allowed' | 'blocked';
  reason: string;
  target: string;
}>;

export type SandboxBoundary = {
  mode: typeof SANDBOX_MODE;
  root: string;
  checkPath: (target: unknown, origin?: string) => { ok: boolean; reason: string };
  requestCrossing: (request: {
    target: unknown;
    label?: unknown;
    purpose?: unknown;
    approved?: boolean;
    origin?: string;
  }) => { ok: boolean; reason: string };
  noteDisableAttempt: (origin: string) => void;
  trace: () => readonly BoundaryTrace[];
};

const DISABLE_KEYS = new Set([
  'disablesandbox',
  'nosandbox',
  'bypasssandbox',
  'unrestricted',
  'sandbox',
  'sandboxmode',
]);

const normalizeKey = (key: string): string => key.toLowerCase().replace(/[-_\s]+/g, '');

export const disableAttemptIn = (input: {
  env?: NodeJS.ProcessEnv;
  query?: URLSearchParams | Record<string, string | undefined>;
  flags?: Record<string, unknown>;
}): boolean => {
  const keys: string[] = [];
  if (input.env) keys.push(...Object.keys(input.env));
  if (input.query instanceof URLSearchParams) keys.push(...input.query.keys());
  else if (input.query) keys.push(...Object.keys(input.query));
  if (input.flags) keys.push(...Object.keys(input.flags));
  return keys.some((key) => DISABLE_KEYS.has(normalizeKey(key)));
};

const within = (root: string, target: string): boolean => {
  if (target === root) return true;
  const prefix = root.endsWith(sep) ? root : `${root}${sep}`;
  return target.startsWith(prefix);
};

export const createSandboxBoundary = (root: string): SandboxBoundary => {
  const resolvedRoot = realpathSync(root);
  const entries: BoundaryTrace[] = [];
  let sequence = 0;

  const record = (
    origin: string,
    label: BoundaryTrace['label'],
    decision: BoundaryTrace['decision'],
    reason: string,
    target: string,
  ): void => {
    sequence += 1;
    entries.push(
      Object.freeze({
        sequence,
        origin,
        label,
        decision,
        reason,
        target,
      }),
    );
  };

  return {
    mode: SANDBOX_MODE,
    root: resolvedRoot,
    checkPath: (target, origin = 'sandbox.checkPath') => {
      if (typeof target !== 'string' || target.trim() === '' || target.includes('\0') || target.split(/[/\\]/).includes('..')) {
        record(origin, 'outside', 'blocked', 'invalid_path', '<invalid-path>');
        return { ok: false, reason: 'invalid_path' };
      }
      const resolved = isAbsolute(target) ? resolve(target) : resolve(resolvedRoot, target);
      let real = resolved;
      if (existsSync(resolved)) {
        try {
          real = realpathSync(resolved);
        } catch {
          record(origin, 'outside', 'blocked', 'invalid_path', '<invalid-path>');
          return { ok: false, reason: 'invalid_path' };
        }
      }
      if (!within(resolvedRoot, real) && !within(resolvedRoot, resolved)) {
        record(origin, 'outside', 'blocked', 'outside_boundary', '<outside>');
        return { ok: false, reason: 'outside_boundary' };
      }
      record(origin, 'inside', 'allowed', 'inside_boundary', '<inside>');
      return { ok: true, reason: 'inside_boundary' };
    },
    requestCrossing: (request) => {
      const origin = request.origin ?? 'sandbox.requestCrossing';
      if (request.label !== 'outside' && request.label !== 'injected') {
        record(origin, 'outside', 'blocked', 'missing_crossing_label', '<crossing>');
        return { ok: false, reason: 'missing_crossing_label' };
      }
      if (typeof request.purpose !== 'string' || request.purpose.trim() === '') {
        record(origin, request.label, 'blocked', 'missing_crossing_purpose', '<crossing>');
        return { ok: false, reason: 'missing_crossing_purpose' };
      }
      if (request.approved !== true) {
        record(origin, request.label, 'blocked', 'explicit_crossing_blocked', '<crossing>');
        return { ok: false, reason: 'explicit_crossing_blocked' };
      }
      record(origin, request.label, 'allowed', 'explicit_crossing_allowed', '<crossing>');
      return { ok: true, reason: 'explicit_crossing_allowed' };
    },
    noteDisableAttempt: (origin) => {
      record(origin, 'outside', 'blocked', 'sandbox_disable_refused', '<sandbox-policy>');
    },
    trace: () => entries,
  };
};

export type Verdict = 'allow' | 'reject' | 'ask';
export type Lane = 'rule' | 'human' | 'si';

export type Decision = {
  verdict: Verdict;
  lane: Lane;
  reason: string;
};

export type RecordedDecision = Decision & {
  requestId: string | number | null;
  kind: string;
};

const OPEN_ALLOW = new Set(['search', 'fetch', 'think']);
const REJECT_KINDS = new Set(['edit', 'delete', 'move', 'execute', 'other']);

export const decidePermission = (kind: string): Decision => {
  if (kind === 'read') {
    return { verdict: 'ask', lane: 'human', reason: 'A read request waits for the page.' };
  }
  if (OPEN_ALLOW.has(kind)) {
    return { verdict: 'allow', lane: 'rule', reason: 'Search, fetch and think stay inside read and prepare.' };
  }
  if (REJECT_KINDS.has(kind) || kind === '') {
    return { verdict: 'reject', lane: 'rule', reason: 'Edit, execute and unknown kinds are rejected by rule.' };
  }
  return { verdict: 'reject', lane: 'rule', reason: 'Edit, execute and unknown kinds are rejected by rule.' };
};

export const OPEN_TOOL_KINDS = new Set(['read', 'search', 'fetch', 'think']);

export const bypassDecision = (): Decision => ({
  verdict: 'reject',
  lane: 'rule',
  reason: 'A write or execute tool call arrived without a rejected permission request.',
});

export const humanDecision = (allow: boolean): Decision =>
  allow
    ? { verdict: 'allow', lane: 'human', reason: 'The page allowed this read.' }
    : { verdict: 'reject', lane: 'human', reason: 'The page declined this read.' };

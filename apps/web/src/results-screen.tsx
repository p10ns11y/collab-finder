import { useEffect, useMemo, useState } from 'react';
import { createActor } from 'xstate';
import {
  findPii, match, MAX_CHARS, MIN_CHARS, OUT_OF_SCOPE_MSG, recover, redactPii, STALE_DAYS,
  type HiddenRow, type MatchProfile, type MatchResult, type MatchRow, type PublicPool, type VisitorError,
} from '../../../packages/core/src/index.ts';
import { resultsMachine } from './results-machine.ts';
import { directionMachine } from './direction-machine.ts';
import { pointWithoutConnectors } from './direction-local.ts';
import { UncheckedLines } from './unchecked-lines.tsx';
import { Alert, Badge, Button, Input, LayoutPopover, Stack, Textarea } from './ui/index.ts';

const ranked = (result: MatchResult): MatchRow[] => [...result.groups.fitsNow, ...result.groups.stepTowardGoal, ...result.groups.stretch];

const postedDates = (pool: PublicPool, rows: ReadonlyArray<MatchRow>): string[] => {
  const byId = new Map(pool.rows.map(row => [row.id, row.posted_at]));
  return [...new Set(rows.flatMap(row => {
    const posted = byId.get(row.id);
    return posted ? [posted.slice(0, 10)] : [];
  }))].sort();
};

const freshnessLine = (pool: PublicPool, result: MatchResult, shown: ReadonlyArray<MatchRow>): string => {
  const checked = pool.checkedRange.to.slice(0, 10);
  const posted = postedDates(pool, shown);
  const postedText = posted.length === 0
    ? 'Posted date unknown.'
    : posted.length === 1
      ? `Posted ${posted[0]}.`
      : `Posted ${posted[0]} to ${posted[posted.length - 1]}.`;
  const stale = result.warnings.find(w => w.kind === 'PoolStale');
  const staleText = stale?.kind === 'PoolStale'
    ? ` Older than ${STALE_DAYS} days (${stale.ageDays} days ago); some roles may have closed since. Check the posting.`
    : '';
  return `Last checked ${checked}. ${postedText}${staleText}`;
};

const nextStep = (row: MatchRow): string =>
  row.status === 'open' ? 'Open the posting and check the details before you apply.' : 'The posting status is unknown. Open it and confirm it is still open.';

const reasonLabel = (row: HiddenRow): string => row.detail;

const points = (n: number): string => (n > 0 ? `+${n}` : String(n));

const errorText = (e: VisitorError): string => {
  const r = recover(e);
  if (e.kind === 'PiiDetected') return 'This looks like personal details. Matching does not need them.';
  if (e.kind === 'OutOfScope') return OUT_OF_SCOPE_MSG;
  if (e.kind === 'ZeroResults') return 'No roles match that description yet.';
  return 'msg' in r ? r.msg : 'Please check your input.';
};

function RoleCard({ row, open, onToggle }: { row: MatchRow; open: boolean; onToggle: () => void }) {
  const panelId = `role-panel-${row.id.replace(/[^a-zA-Z0-9_-]/g, '-')}`;
  useEffect(() => {
    if (!open) return undefined;
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') onToggle(); };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onToggle]);
  return (
    <article className="reveal rounded-lg border border-hairline bg-surface shadow-sm">
      <button type="button" data-posting-id={row.id} data-testid="role-open" aria-expanded={open} aria-controls={panelId}
        className="flex w-full items-start justify-between gap-3 p-4 text-left focus-visible:outline-2 focus-visible:outline-accent"
        onClick={onToggle}>
        <span>
          <span className="block text-base font-semibold">{row.title}</span>
          <span className="mt-1 block text-sm text-text-muted">{row.company}{row.location ? ` · ${row.location}` : ''}</span>
        </span>
        <span className="flex shrink-0 items-center gap-2">
          <Badge className="tabular-nums"><span className="sr-only">Score </span>{row.score}</Badge>
          <svg aria-hidden="true" viewBox="0 0 16 16" className={`size-4 text-text-muted ${open ? 'rotate-180' : ''}`}>
            <path d="M3 6l5 5 5-5" fill="none" stroke="currentColor" strokeWidth="1.5" />
          </svg>
        </span>
      </button>
      <div id={panelId} className="role-detail" data-open={open} inert={!open} data-testid={open ? 'role-detail' : undefined} data-rounding={open ? row.trace.rounding : undefined}>
        {open && (
          <div className="px-4 pb-4">
            <p className="text-sm text-text-muted">Points added and removed</p>
            <ul className="mt-2 grid gap-1" data-testid="score-trace">
              {row.trace.steps.map(s => (
                <li key={s.factor} className="flex justify-between gap-3 text-sm">
                  <span>{s.detail}</span>
                  <span className="tabular-nums text-right">{points(s.points)}</span>
                </li>
              ))}
              {row.trace.rounding !== 0 && (
                <li className="flex justify-between gap-3 text-sm" data-testid="trace-rounding">
                  <span>Rounding to steps of five</span>
                  <span className="tabular-nums text-right">{points(row.trace.rounding)}</span>
                </li>
              )}
              <li className="mt-1 flex justify-between gap-3 border-t border-hairline pt-2 text-sm font-semibold" data-testid="trace-shown">
                <span>Shown score</span>
                <span className="tabular-nums text-right">{row.trace.shown}</span>
              </li>
            </ul>
            <p className="mt-3 text-sm" data-testid="next-step">{nextStep(row)}</p>
            <a className="mt-2 inline-flex min-h-11 items-center text-sm underline" href={row.url} target="_blank" rel="noopener noreferrer">Open posting</a>
          </div>
        )}
      </div>
    </article>
  );
}

export default function ResultsScreen({ pool }: { pool: PublicPool }) {
  const actor = useMemo(() => createActor(resultsMachine).start(), []);
  const direction = useMemo(() => createActor(directionMachine).start(), []);
  const [step, setStep] = useState(actor.getSnapshot().value);
  const [unchecked, setUnchecked] = useState<ReadonlyArray<string>>([]);
  useEffect(() => {
    const sub = actor.subscribe(s => setStep(s.value));
    return () => { sub.unsubscribe(); actor.stop(); };
  }, [actor]);
  useEffect(() => {
    const sub = direction.subscribe(s => setUnchecked(s.context.unchecked));
    return () => { sub.unsubscribe(); direction.stop(); };
  }, [direction]);
  const [description, setDescription] = useState('');
  const [result, setResult] = useState<MatchResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const [openId, setOpenId] = useState<string | null>(null);
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [cities, setCities] = useState('');
  const [needsSponsorship, setNeedsSponsorship] = useState(false);
  const [authorized, setAuthorized] = useState('');
  const pii = useMemo(() => [...new Set(findPii(description).map(s => s.pii))], [description]);

  const profile = (over: Partial<MatchProfile> = {}): MatchProfile => ({
    description,
    cities: (over.cities ?? cities.split(',').map(s => s.trim()).filter(Boolean)),
    needsSponsorship: over.needsSponsorship ?? needsSponsorship,
    workAuthorizedIn: (over.workAuthorizedIn ?? authorized.split(',').map(s => s.trim()).filter(Boolean)),
  });

  const run = (over: Partial<MatchProfile> = {}) => {
    const ask = profile(over);
    if (ask.description.trim().length < MIN_CHARS) { setError(`At least ${MIN_CHARS} characters.`); return; }
    const r = match(ask, pool, { limit: pool.rows.length });
    const drive = () => {
      if (direction.getSnapshot().can({ type: 'EDIT' })) direction.send({ type: 'EDIT' });
      direction.send({ type: 'DESCRIBE', text: ask.description });
      const pointed = pointWithoutConnectors({ description: ask.description, pool, now: new Date() });
      direction.send({ type: 'POINTED', destinations: pointed.destinations, marketUsable: pointed.marketUsable, moves: pointed.moves });
    };
    if (r.isErr()) {
      setResult(null);
      setError(errorText(r.error));
      if (r.error.kind === 'ZeroResults') drive();
      return;
    }
    setError(null);
    setResult(r.value);
    setMore(false);
    setOpenId(null);
    actor.send({ type: 'MATCHED' });
    drive();
  };

  const rows = result ? ranked(result) : [];
  const shown = more ? rows : rows.slice(0, 3);
  const askCities = rows.some(r => r.remote === 'onsite') || (result?.hidden.some(h => h.reason === 'onsite-excluded-city') ?? false);
  const askSponsor = rows.some(r => r.region !== null && r.region !== 'remote-anywhere') || (result?.warnings.some(w => w.kind === 'SponsorshipUnknown') ?? false) || (result?.hidden.some(h => h.reason === 'no-sponsorship') ?? false);

  return (
    <section aria-labelledby="q-work" className="grid w-full gap-6" data-testid="reveal" data-column="main" data-step={String(step)}>
      <Stack gap={4}>
        <h2 id="q-work" className="text-xl font-semibold tracking-tight text-balance sm:text-3xl">What work have you been doing?</h2>
        <label className="grid gap-2 text-sm text-text-muted">
          A few lines is enough. This stays in this tab.
          <Textarea value={description} maxLength={MAX_CHARS + 200} rows={3} className="min-h-24" onChange={e => setDescription(e.target.value)}
            placeholder="e.g. Senior backend engineer, Go and Postgres, distributed systems" autoComplete="off" spellCheck data-testid="free-text" />
        </label>
        {pii.length > 0 && (
          <Alert tone="warn" role="alert" data-testid="pii-warning">
            This looks like personal details ({pii.join(', ')}). Matching does not need it.
            <Button type="button" variant="outline" size="sm" className="ml-2" onClick={() => setDescription(d => redactPii(d))}>Remove them</Button>
          </Alert>
        )}
        <div className="grid justify-items-start gap-3">
          <Button type="button" data-testid="find-roles" onClick={() => run()} disabled={pii.length > 0}>Find roles</Button>
          <a className="text-sm text-text-muted underline" href="#all">Show all options</a>
        </div>
        {error && <Alert tone="trap" data-testid="out-of-scope">{error}</Alert>}
      </Stack>

      {result && (
        <div className="reveal grid gap-4" data-testid="results">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 className="text-xl font-semibold">Three roles that fit</h2>
            {(askCities || askSponsor) && (
              <LayoutPopover
                open={filtersOpen}
                onOpenChange={open => { setFiltersOpen(open); actor.send({ type: open ? 'OPEN_FILTERS' : 'CLOSE' }); }}
                title="Place and work rights"
                trigger={<Button type="button" variant="outline" data-testid="open-filters" onClick={() => { setFiltersOpen(true); actor.send({ type: 'OPEN_FILTERS' }); }}>Place and work rights</Button>}
              >
                <div className="grid gap-3">
                  {askCities && (
                    <label className="grid w-full gap-1 text-sm">
                      Cities you can work on-site
                      <Input value={cities} onChange={e => setCities(e.target.value)} placeholder="e.g. Gothenburg" autoComplete="off" data-testid="cities" />
                    </label>
                  )}
                  {askSponsor && (
                    <>
                      <label className="flex min-h-11 items-center gap-2 text-sm">
                        <input type="checkbox" className="size-4 accent-text" checked={needsSponsorship} onChange={e => setNeedsSponsorship(e.target.checked)} data-testid="needs-sponsorship" />
                        I need visa sponsorship
                      </label>
                      <label className="grid w-full gap-1 text-sm">
                        Countries where you can work now
                        <Input value={authorized} onChange={e => setAuthorized(e.target.value)} placeholder="e.g. SE, EU" autoComplete="off" data-testid="work-rights" />
                      </label>
                    </>
                  )}
                </div>
                <Button type="button" variant="outline" onClick={() => { run(); setFiltersOpen(false); actor.send({ type: 'CLOSE' }); }}>Apply</Button>
              </LayoutPopover>
            )}
          </div>
          <p className="text-sm text-text-muted" data-testid="results-freshness">{freshnessLine(pool, result, shown)}</p>
          {result.warnings.filter(w => w.kind === 'SponsorshipUnknown' || w.kind === 'LocationUnknown').map(w => (
            <Alert key={w.kind} tone="warn" data-testid={w.kind === 'SponsorshipUnknown' ? 'warn-sponsorship' : 'warn-location'}>
              {w.kind === 'SponsorshipUnknown' ? 'Some postings do not say whether they sponsor a visa. They stay in the list.' : 'Some on-site postings do not name a city. They stay in the list.'}
            </Alert>
          ))}
          <ul className="grid gap-3" data-testid="best-roles">
            {shown.map(row => (
              <li key={row.id}>
                <RoleCard row={row} open={openId === row.id} onToggle={() => {
                  const open = openId !== row.id;
                  setOpenId(open ? row.id : null);
                  actor.send(open ? { type: 'OPEN_ROLE', id: row.id } : { type: 'CLOSE' });
                }} />
              </li>
            ))}
          </ul>
          {!more && rows.length > 3 && (
            <div><Button type="button" variant="outline" data-testid="show-more" onClick={() => { setMore(true); actor.send({ type: 'SHOW_MORE' }); }}>Show more</Button></div>
          )}
          {result.hidden.length > 0 && (
            <div data-testid="hidden-roles">
              <h3 className="text-base font-semibold">Hidden roles</h3>
              <ul className="mt-2 grid gap-2">
                {result.hidden.map(h => (
                  <li key={h.id} className="text-sm text-text-muted" data-reason={h.reason}>{h.title} at {h.company}: {reasonLabel(h)}</li>
                ))}
              </ul>
            </div>
          )}
        </div>
      )}
      <UncheckedLines lines={unchecked} />
    </section>
  );
}

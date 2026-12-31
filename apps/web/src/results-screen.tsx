import { useEffect, useMemo, useState } from 'react';
import { createActor } from 'xstate';
import {
  findPii, match, MAX_CHARS, MIN_CHARS, OUT_OF_SCOPE_MSG, recover, redactPii,
  type HiddenRow, type MatchProfile, type MatchResult, type MatchRow, type PublicPool, type VisitorError,
} from '../../../packages/core/src/index.ts';
import { resultsMachine } from './results-machine.ts';
import { Alert, Button, FilterBar, Input, LayoutPopover, Stack, Textarea } from './ui/index.ts';

const ranked = (result: MatchResult): MatchRow[] => [...result.groups.fitsNow, ...result.groups.stepTowardGoal, ...result.groups.stretch];

const nextStep = (row: MatchRow): string =>
  row.status === 'open' ? 'Open the posting and check the details before you apply.' : 'The posting status is unknown. Open it and confirm it is still open.';

const reasonLabel = (row: HiddenRow): string => {
  if (row.reason === 'onsite-excluded-city') return row.detail;
  if (row.reason === 'no-sponsorship') return row.detail;
  return row.detail;
};

const errorText = (e: VisitorError): string => {
  const r = recover(e);
  if (e.kind === 'PiiDetected') return 'This looks like personal details. Matching does not need them.';
  if (e.kind === 'OutOfScope') return OUT_OF_SCOPE_MSG;
  if (e.kind === 'ZeroResults') return 'No roles match that description yet.';
  return 'msg' in r ? r.msg : 'Please check your input.';
};

export default function ResultsScreen({ pool }: { pool: PublicPool }) {
  const actor = useMemo(() => createActor(resultsMachine).start(), []);
  const [step, setStep] = useState(actor.getSnapshot().value);
  useEffect(() => {
    const sub = actor.subscribe(s => setStep(s.value));
    return () => { sub.unsubscribe(); actor.stop(); };
  }, [actor]);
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
    if (r.isErr()) { setResult(null); setError(errorText(r.error)); return; }
    setError(null);
    setResult(r.value);
    setMore(false);
    setOpenId(null);
    actor.send({ type: 'MATCHED' });
  };

  const rows = result ? ranked(result) : [];
  const shown = more ? rows : rows.slice(0, 3);
  const askCities = rows.some(r => r.remote === 'onsite') || (result?.hidden.some(h => h.reason === 'onsite-excluded-city') ?? false);
  const askSponsor = rows.some(r => r.region !== null && r.region !== 'remote-anywhere') || (result?.warnings.some(w => w.kind === 'SponsorshipUnknown') ?? false) || (result?.hidden.some(h => h.reason === 'no-sponsorship') ?? false);
  const activeFilters = (cities.trim() ? 1 : 0) + (needsSponsorship ? 1 : 0);

  return (
    <section aria-labelledby="q-work" className="grid max-w-3xl gap-6" data-testid="reveal" data-step={String(step)}>
      <Stack gap={4}>
        <div className="flex items-baseline justify-between gap-3">
          <h2 id="q-work" className="text-xl font-semibold tracking-tight text-balance sm:text-3xl">What work have you been doing?</h2>
          <a className="shrink-0 text-sm text-text-muted underline" href="#all">Show all options</a>
        </div>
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
        <div>
          <Button type="button" data-testid="find-roles" onClick={() => run()} disabled={pii.length > 0}>Find roles</Button>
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
                <FilterBar activeCount={activeFilters}>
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
                </FilterBar>
                <Button type="button" onClick={() => { run(); setFiltersOpen(false); actor.send({ type: 'CLOSE' }); }}>Apply</Button>
              </LayoutPopover>
            )}
          </div>
          {result.warnings.filter(w => w.kind === 'SponsorshipUnknown' || w.kind === 'LocationUnknown').map(w => (
            <Alert key={w.kind} tone="warn" data-testid={w.kind === 'SponsorshipUnknown' ? 'warn-sponsorship' : 'warn-location'}>
              {w.kind === 'SponsorshipUnknown' ? 'Some postings do not say whether they sponsor a visa. They stay in the list.' : 'Some on-site postings do not name a city. They stay in the list.'}
            </Alert>
          ))}
          <ul className="grid gap-3" data-testid="best-roles">
            {shown.map(row => (
              <li key={row.id}>
                <LayoutPopover
                  flow
                  open={openId === row.id}
                  onOpenChange={open => { setOpenId(open ? row.id : null); actor.send(open ? { type: 'OPEN_ROLE', id: row.id } : { type: 'CLOSE' }); }}
                  title={row.title}
                  trigger={(
                    <button type="button" data-posting-id={row.id} data-testid="role-open" aria-expanded={openId === row.id}
                      className="reveal w-full rounded-lg border border-border bg-surface p-4 text-left shadow-sm transition-transform hover:-translate-y-0.5 focus-visible:outline-2 focus-visible:outline-accent"
                      onClick={() => { const open = openId !== row.id; setOpenId(open ? row.id : null); actor.send(open ? { type: 'OPEN_ROLE', id: row.id } : { type: 'CLOSE' }); }}>
                      <span className="block text-base font-semibold">{row.title}</span>
                      <span className="mt-1 block text-sm text-text-muted">{row.company}{row.location ? ` · ${row.location}` : ''}</span>
                      <span className="mt-2 block text-sm">Score {row.score}</span>
                    </button>
                  )}
                >
                  <p className="text-sm text-text-muted">Points added and removed</p>
                  <ul className="grid gap-1" data-testid="score-trace">
                    {row.trace.steps.map(s => (
                      <li key={s.factor} className="flex justify-between gap-3 text-sm">
                        <span>{s.detail}</span>
                        <span className="tabular-nums">{s.points > 0 ? `+${s.points}` : s.points}</span>
                      </li>
                    ))}
                    <li className="flex justify-between gap-3 text-sm">
                      <span>Rounding to steps of five</span>
                      <span className="tabular-nums">{row.trace.rounding > 0 ? `+${row.trace.rounding}` : row.trace.rounding}</span>
                    </li>
                    <li className="flex justify-between gap-3 text-sm font-semibold">
                      <span>Shown score</span>
                      <span className="tabular-nums">{row.trace.shown}</span>
                    </li>
                  </ul>
                  <p className="text-sm" data-testid="next-step">{nextStep(row)}</p>
                  <a className="inline-flex min-h-11 items-center text-sm underline" href={row.url} target="_blank" rel="noopener noreferrer">Open posting</a>
                </LayoutPopover>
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
    </section>
  );
}

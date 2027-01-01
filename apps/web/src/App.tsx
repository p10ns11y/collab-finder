import { lazy, Suspense, useCallback, useEffect, useState } from 'react';
import { poolStats, readPool, companyCount, OUT_OF_SCOPE_MSG, type PublicPool } from '../../../packages/core/src/index.ts';
import { Alert } from './components/ui/alert.tsx';
import { Button } from './components/ui/button.tsx';

const REMOVAL_URL = 'https://github.com/p10ns11y/kanithanj.ai/issues/new?template=remove-listing.yml';

const ResultsScreen = lazy(() => import('./results-screen.tsx'));

export function App() {
  const [pool, setPool] = useState<PublicPool | null>(null);
  const [down, setDown] = useState(false);

  const loadPool = useCallback(() => {
    setDown(false);
    const getJson = (path: string, bust: string) => fetch(`${path}${bust}`, { credentials: 'same-origin', cache: bust ? 'reload' : 'default' })
      .then(r => (r.ok ? r.json() as Promise<unknown> : Promise.reject(new Error(String(r.status)))));
    const attempt = (bust: string): Promise<PublicPool> => getJson('/pool.json', bust)
      .then(async (index: unknown) => {
        const head = index as { shards?: unknown; version?: unknown; checkedRange?: unknown };
        if (!Array.isArray(head.shards)) return index;
        const parts = await Promise.all(head.shards.filter((f): f is string => typeof f === 'string' && /^pool-\d+\.json$/.test(f)).map(f => getJson(`/${f}`, bust)));
        return { version: head.version, checkedRange: head.checkedRange, rows: parts.flatMap(p => ((p as { rows?: unknown }).rows as unknown[] | undefined) ?? []) };
      })
      .then((raw: unknown) => { const p = readPool(raw); return p.isOk() ? p.value : Promise.reject(new Error(p.error.kind)); });
    const refreshWorker = () => navigator.serviceWorker?.getRegistration().then(reg => reg?.update()).catch(() => undefined);
    attempt('').catch(() => { void refreshWorker(); return attempt(`?r=${Date.now()}`); })
      .then(p => { poolStats(p); setPool(p); }, () => setDown(true));
  }, []);
  useEffect(loadPool, [loadPool]);

  return (
    <div className="mx-auto w-full max-w-[40rem] px-4 py-4 sm:px-6 sm:py-6">
      <header className="mb-4 sm:mb-6" data-column="header">
        <div className="flex min-h-11 flex-wrap items-center justify-between gap-3">
          <h1 className="text-sm font-semibold tracking-tight text-text-muted">kanithanj.ai</h1>
          <div className="ml-auto flex min-h-11 items-center justify-end" data-sw-slot="">
            <nav className="min-h-11 items-center justify-end gap-3" data-sw-links="" aria-label="Site">
              <a className="inline-flex min-h-11 items-center text-xs text-text-muted underline focus-visible:outline-2 focus-visible:outline-accent" href="/privacy">Privacy and terms</a>
            </nav>
          </div>
        </div>
        <p className="mt-1 text-xs text-text-muted" data-testid="freshness">
          {pool
            ? `${pool.rows.length.toLocaleString('en')} engineering roles at ${companyCount(pool).toLocaleString('en')} tech companies, checked ${pool.checkedRange.to.slice(0, 10)}.`
            : OUT_OF_SCOPE_MSG}
        </p>
      </header>

      {!pool && !down && <p role="status" className="mb-6 text-text-muted">Loading roles…</p>}
      {down && (
        <Alert tone="broken" className="mb-6" role="alert">
          Could not load the roles. Check your connection. <Button variant="outline" size="sm" className="ml-2" onClick={loadPool}>Try again</Button>
        </Alert>
      )}

      {pool && <Suspense fallback={<p role="status" className="text-text-muted">Loading…</p>}><ResultsScreen pool={pool} /></Suspense>}

      <footer className="mt-12 border-t border-hairline pt-4 text-xs text-text-muted" data-column="footer">
        <p>Public job facts and links only. Postings belong to the employers; always check the posting before applying.</p>
        <p className="mt-2">Sources: employers' public job boards on Greenhouse, Ashby, Lever and Workable, Platsbanken (JobTech, CC0) and Teamtailor career pages. No posting text is copied.</p>
        <p className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1">
          <a className="inline-flex min-h-11 items-center underline focus-visible:outline-2 focus-visible:outline-accent" href={REMOVAL_URL} rel="noopener noreferrer" target="_blank">Ask to remove a listing</a>
          <a className="inline-flex min-h-11 items-center underline focus-visible:outline-2 focus-visible:outline-accent" href="/privacy">Privacy and terms</a>
        </p>
      </footer>
    </div>
  );
}

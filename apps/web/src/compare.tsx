import { useEffect, type ReactNode } from 'react';
import { Badge } from './components/ui/badge.tsx';
import { Card } from './components/ui/card.tsx';
import {
  CAREER_OPS_URL,
  VISUALIZER_URL,
  borrowFromCareerOps,
  borrowFromHere,
  harnessClose,
  intro,
  pageTitle,
  sectionBorrow,
  sectionHarness,
  sectionShare,
  sectionSummary,
  shareLead,
  statusHelp,
  summary,
  workParts,
  type CompareItem,
  type Status,
} from './compare-copy.ts';

const LINK_CLASS = 'underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent';

const KNOWN_LINKS: readonly { label: string; href: string }[] = [
  { label: 'career-ops', href: CAREER_OPS_URL },
  { label: 'Visualizer', href: VISUALIZER_URL },
];

function toneFor(status: Status): 'ok' | 'warn' | 'neutral' {
  switch (status) {
    case 'Built':
      return 'ok';
    case 'Built in part':
      return 'warn';
    case 'Planned':
      return 'neutral';
    default: {
      const neverStatus: never = status;
      return neverStatus;
    }
  }
}

function StatusBadge({ status }: { status: Status }) {
  return <Badge tone={toneFor(status)}>{status}</Badge>;
}

function LinkedText({ text }: { text: string }) {
  const hits: { start: number; end: number; href: string; label: string }[] = [];
  for (const link of KNOWN_LINKS) {
    let from = 0;
    while (from < text.length) {
      const start = text.indexOf(link.label, from);
      if (start < 0) break;
      hits.push({ start, end: start + link.label.length, href: link.href, label: link.label });
      from = start + link.label.length;
    }
  }
  hits.sort((a, b) => a.start - b.start);
  const nodes: ReactNode[] = [];
  let cursor = 0;
  for (const [index, hit] of hits.entries()) {
    if (hit.start < cursor) continue;
    if (hit.start > cursor) nodes.push(text.slice(cursor, hit.start));
    nodes.push(
      <a key={`${hit.start}-${index}`} className={LINK_CLASS} href={hit.href} rel="noopener noreferrer" target="_blank">
        {hit.label}
      </a>,
    );
    cursor = hit.end;
  }
  if (cursor < text.length) nodes.push(text.slice(cursor));
  return nodes;
}

function ItemCard({ item }: { item: CompareItem }) {
  return (
    <Card className="flex h-full flex-col gap-3">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <h3 className="text-sm font-semibold">{item.title}</h3>
        <StatusBadge status={item.status} />
      </div>
      {item.text.map((line, index) => (
        <p key={`${item.title}-${index}`} className="text-sm">
          <LinkedText text={line} />
        </p>
      ))}
    </Card>
  );
}

export default function ComparePage() {
  useEffect(() => {
    document.title = 'Compare with career-ops · kanithanj.ai';
    document.querySelector('meta[name="description"]')?.setAttribute(
      'content',
      'How kanithanj.ai compares with career-ops, and how an application waits for approval before it is sent.',
    );
  }, []);

  return (
    <div className="mx-auto max-w-[1440px] px-4 py-6 sm:px-6 lg:px-12 lg:py-12 xl:px-16" data-testid="compare-page">
      <header className="mb-6">
        <p className="text-sm font-semibold tracking-tight text-text-muted">
          <a className={`inline-flex min-h-11 items-center ${LINK_CLASS}`} href="/">kanithanj.ai</a>
        </p>
      </header>
      <main>
        <h1 className="text-3xl font-semibold tracking-tight">{pageTitle}</h1>
        <div className="mt-4 grid max-w-3xl gap-4">
          {intro.map(line => (
            <p key={line} className="text-sm">
              <LinkedText text={line} />
            </p>
          ))}
        </div>
        <ul className="mt-8 grid gap-4 md:grid-cols-3">
          {statusHelp.map(row => (
            <li key={row.status}>
              <Card className="h-full">
                <StatusBadge status={row.status} />
                <p className="mt-3 text-sm">{row.text}</p>
              </Card>
            </li>
          ))}
        </ul>

        <section className="mt-12" aria-labelledby="borrow-heading" data-testid="compare-borrow">
          <h2 id="borrow-heading" className="text-xl font-semibold tracking-tight">{sectionBorrow}</h2>
          <div className="mt-6 grid gap-4 lg:grid-cols-2">
            {borrowFromCareerOps.map(item => <ItemCard key={item.title} item={item} />)}
          </div>
        </section>

        <section className="mt-12" aria-labelledby="share-heading" data-testid="compare-share">
          <h2 id="share-heading" className="text-xl font-semibold tracking-tight">{sectionShare}</h2>
          <div className="mt-4 grid max-w-3xl gap-4">
            {shareLead.map(line => (
              <p key={line} className="text-sm">
                <LinkedText text={line} />
              </p>
            ))}
          </div>
          <div className="mt-6 grid gap-4 lg:grid-cols-2">
            {borrowFromHere.map(item => <ItemCard key={item.title} item={item} />)}
          </div>
        </section>

        <section className="mt-12" aria-labelledby="harness-heading" data-testid="compare-harness">
          <h2 id="harness-heading" className="text-xl font-semibold tracking-tight">{sectionHarness}</h2>
          {workParts.map(part => (
            <div key={part.title} className="mt-8">
              <h3 className="text-base font-semibold tracking-tight">{part.title}</h3>
              <div className="mt-4 grid max-w-3xl gap-4">
                {part.lead.map(line => (
                  <p key={line} className="text-sm">
                    <LinkedText text={line} />
                  </p>
                ))}
              </div>
              <ol className="mt-6 grid gap-4">
                {part.steps.map((step, index) => (
                  <li key={step.text}>
                    <Card>
                      <p className="text-sm font-semibold text-text-muted">{index + 1}</p>
                      <p className="mt-2 text-base">{step.text}</p>
                      <p className="mt-2 text-sm text-text-muted">Why: {step.why}</p>
                    </Card>
                  </li>
                ))}
              </ol>
            </div>
          ))}
          <div className="mt-6 grid max-w-3xl gap-4">
            {harnessClose.map(line => (
              <p key={line} className="text-sm">{line}</p>
            ))}
          </div>
        </section>

        <section className="mt-12" aria-labelledby="summary-heading" data-testid="compare-summary">
          <h2 id="summary-heading" className="text-xl font-semibold tracking-tight">{sectionSummary}</h2>
          <div className="mt-4 grid max-w-3xl gap-4">
            {summary.map(line => (
              <p key={line} className="text-base">
                <LinkedText text={line} />
              </p>
            ))}
          </div>
        </section>
      </main>
      <footer className="mt-12 border-t border-border pt-4 text-xs text-text-muted">
        <p className="flex flex-wrap items-center gap-x-4 gap-y-1">
          <a className={`inline-flex min-h-11 items-center ${LINK_CLASS}`} href="/">Back to kanithanj.ai</a>
          <a className={`inline-flex min-h-11 items-center ${LINK_CLASS}`} href="/privacy">Privacy and terms</a>
        </p>
      </footer>
    </div>
  );
}

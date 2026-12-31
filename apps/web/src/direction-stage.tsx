import { useEffect, useRef, useState } from 'react';
import { checkedLabel, type DirectionMove } from './direction-data.ts';
import type { AboutMe } from './tracking-store.ts';
import { Button, Input } from './ui/index.ts';

const STAGES = ['Prepare', 'Find', 'Tailor', 'Review', 'Move', 'Track'] as const;

export function stageIndexFor(stateKey: string): number {
  if (stateKey === 'ask' || stateKey === 'pointing') return 0;
  if (stateKey === 'results' || stateKey === 'alternatives' || stateKey === 'screening' || stateKey === 'flagged' || stateKey === 'dropped') return 1;
  if (stateKey.startsWith('destinationOpen') || stateKey === 'researching' || stateKey === 'packDraft' || stateKey === 'packPreview') return 2;
  if (stateKey === 'awaitingApproval') return 3;
  if (stateKey === 'approved' || stateKey === 'moved') return 4;
  return 5;
}

export function StageLine({ stateKey }: { stateKey: string }) {
  const active = stageIndexFor(stateKey);
  return (
    <nav aria-label="Progress" data-testid="stage-line" className="pt-1">
      <ol className="flex flex-wrap items-center gap-x-4 gap-y-1.5 text-xs text-muted">
        {STAGES.map((label, i) => (
          <li key={label} aria-current={i === active ? 'step' : undefined} className="inline-flex items-center gap-1.5">
            <span
              aria-hidden="true"
              className={
                i === active
                  ? 'inline-block size-1.5 rounded-pill border border-accent bg-accent'
                  : i < active
                    ? 'inline-block size-1.5 rounded-pill border border-accent bg-transparent'
                    : 'inline-block size-1.5 rounded-pill border border-border bg-transparent'
              }
            />
            <span className={i === active ? 'font-semibold text-text' : ''}>{label}</span>
          </li>
        ))}
      </ol>
    </nav>
  );
}

const PAGE_SIZE = 5;

export function FlaggedSection({
  flagged,
  onKeep,
  onDrop,
}: {
  flagged: ReadonlyArray<DirectionMove>;
  onKeep: (move: DirectionMove) => void;
  onDrop: (move: DirectionMove) => void;
}) {
  const [open, setOpen] = useState(false);
  const [page, setPage] = useState(0);
  if (flagged.length === 0) return null;
  const pageCount = Math.max(1, Math.ceil(flagged.length / PAGE_SIZE));
  const safePage = Math.min(page, pageCount - 1);
  const start = safePage * PAGE_SIZE;
  const slice = flagged.slice(start, start + PAGE_SIZE);
  const end = start + slice.length;

  return (
    <section aria-label="Flagged moves" data-testid="flagged-section" className="rounded-md border border-hairline bg-raised p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <p className="text-sm text-muted" data-testid="flagged-summary">
          Flagged: {flagged.length} · each with a reason and the date checked
        </p>
        <Button
          type="button"
          variant="outline"
          size="sm"
          aria-expanded={open}
          data-testid="flagged-toggle"
          onClick={() => setOpen(v => !v)}
        >
          {open ? 'Hide' : 'Show'}
        </Button>
      </div>
      {open && (
        <div className="mt-3 border-t border-hairline pt-3">
          <ul className="grid gap-3" data-testid="flagged-list">
            {slice.map(item => (
              <li
                key={item.id}
                data-testid="flagged-row"
                data-flag-code={item.flagCode ?? 'flagged'}
                className="flex flex-wrap items-start justify-between gap-2 border-b border-hairline pb-3 last:border-b-0 last:pb-0"
              >
                <div className="min-w-0 flex-1">
                  <p className="text-sm font-semibold text-text break-words">
                    {item.title}{item.organisationName ? ` · ${item.organisationName}` : ''}
                  </p>
                  <p className="mt-1 text-sm tabular-nums text-flag break-words">
                    {item.flagReason ?? item.reason} · {checkedLabel(item.checkedAt)}
                  </p>
                </div>
                <div className="flex flex-wrap gap-2">
                  <Button type="button" variant="outline" size="sm" data-testid="flagged-keep" onClick={() => onKeep(item)}>
                    Keep
                  </Button>
                  <Button type="button" variant="outline" size="sm" data-testid="flagged-drop" onClick={() => onDrop(item)}>
                    Drop
                  </Button>
                </div>
              </li>
            ))}
          </ul>
          {pageCount > 1 && (
            <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-hairline pt-3 text-xs tabular-nums text-muted">
              <span>Showing {start + 1}–{end} of {flagged.length}</span>
              <div className="flex gap-2">
                <Button type="button" variant="outline" size="sm" disabled={safePage === 0} onClick={() => setPage(p => Math.max(0, p - 1))}>
                  Previous
                </Button>
                <Button type="button" variant="outline" size="sm" disabled={safePage >= pageCount - 1} onClick={() => setPage(p => Math.min(pageCount - 1, p + 1))}>
                  Next
                </Button>
              </div>
            </div>
          )}
        </div>
      )}
    </section>
  );
}

export function AboutMeDialog({
  open,
  aboutMe,
  onClose,
  onSave,
}: {
  open: boolean;
  aboutMe: AboutMe;
  onClose: () => void;
  onSave: (next: AboutMe) => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [cities, setCities] = useState(aboutMe.cities.join(', '));
  const [needsSponsorship, setNeedsSponsorship] = useState(aboutMe.needsSponsorship);
  const [authorized, setAuthorized] = useState(aboutMe.workAuthorizedIn.join(', '));
  const [languages, setLanguages] = useState(aboutMe.languages.join(', '));

  useEffect(() => {
    setCities(aboutMe.cities.join(', '));
    setNeedsSponsorship(aboutMe.needsSponsorship);
    setAuthorized(aboutMe.workAuthorizedIn.join(', '));
    setLanguages(aboutMe.languages.join(', '));
  }, [aboutMe, open]);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (open && !el.open) el.showModal();
    if (!open && el.open) el.close();
  }, [open]);

  if (!open) return null;

  const submit = () => {
    const split = (s: string) => s.split(',').map(v => v.trim()).filter(Boolean);
    const countries = split(authorized);
    onSave({
      cities: split(cities),
      needsSponsorship,
      workAuthorizedIn: countries,
      languages: split(languages),
      workRightsAnswered: needsSponsorship || countries.length > 0,
    });
    onClose();
  };

  return (
    <dialog
      ref={ref}
      aria-labelledby="about-me-title"
      data-testid="about-me-dialog"
      onCancel={e => { e.preventDefault(); onClose(); }}
      className="fixed inset-0 z-50 m-auto max-h-[85dvh] w-[min(30rem,calc(100vw-2rem))] overflow-y-auto rounded-lg border border-hairline bg-raised p-0 text-text shadow-[var(--shadow-raised)] backdrop:bg-surface/80"
    >
      <div className="p-4 sm:p-6">
        <div className="flex items-start justify-between gap-2">
          <h2 id="about-me-title" className="text-xl font-semibold">About me</h2>
          <Button type="button" variant="outline" size="sm" onClick={onClose}>Close</Button>
        </div>
        <p className="mt-2 text-sm text-muted">
          Stays in this tab unless you opt in to local tracking.
        </p>
        <div className="mt-4 grid gap-4">
          <label className="grid gap-1 text-sm">
            Cities you can work on-site
            <Input value={cities} onChange={e => setCities(e.target.value)} placeholder="e.g. Stockholm, Berlin" autoComplete="off" data-testid="about-cities" />
          </label>
          <label className="flex min-h-11 items-center gap-2 text-sm">
            <input
              type="checkbox"
              className="size-4 accent-accent"
              checked={needsSponsorship}
              onChange={e => setNeedsSponsorship(e.target.checked)}
              data-testid="about-sponsorship"
            />
            I need visa sponsorship
          </label>
          <label className="grid gap-1 text-sm">
            Countries where you can work now
            <Input value={authorized} onChange={e => setAuthorized(e.target.value)} placeholder="e.g. SE, EU" autoComplete="off" data-testid="about-work-rights" />
          </label>
          <label className="grid gap-1 text-sm">
            Languages you work in
            <Input value={languages} onChange={e => setLanguages(e.target.value)} placeholder="e.g. English, Swedish" autoComplete="off" data-testid="about-languages" />
          </label>
        </div>
      </div>
      <div className="flex flex-wrap justify-end gap-2 border-t border-hairline px-4 py-3 sm:px-6">
        <Button type="button" variant="outline" onClick={() => {
          onSave({ cities: [], needsSponsorship: false, workAuthorizedIn: [], languages: [], workRightsAnswered: false });
          onClose();
        }}>
          As it was
        </Button>
        <Button type="button" data-testid="about-show-results" onClick={submit}>
          Show results
        </Button>
      </div>
    </dialog>
  );
}

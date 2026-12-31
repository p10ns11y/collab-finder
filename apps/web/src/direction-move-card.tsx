import { useEffect, useRef, useState } from 'react';
import {
  checkedLabel,
  contextualPromptFor,
  postedLabel,
  type ContextualPrompt,
  type DirectionMove,
} from './direction-data.ts';
import type { MoveRecord } from './direction-machine.ts';
import type { AboutMe } from './tracking-store.ts';
import { DirectionPack } from './direction-pack.tsx';
import { Badge, Button, Input } from './ui/index.ts';

const pointsText = (n: number): string => (n > 0 ? `+${n}` : String(n));

function ContextualPromptRow({
  prompt,
  onSave,
}: {
  prompt: ContextualPrompt;
  onSave: (kind: ContextualPrompt['kind'], value: string) => void;
}) {
  const [val, setVal] = useState('');
  return (
    <form
      data-testid={`context-prompt-${prompt.kind}`}
      className="mt-4 flex flex-wrap items-end gap-2 rounded-sm bg-flag-bg px-3.5 py-3 text-flag"
      onSubmit={e => {
        e.preventDefault();
        if (val.trim()) onSave(prompt.kind, val.trim());
      }}
    >
      <label className="grid min-w-0 flex-1 gap-1.5 text-sm font-medium text-flag">
        {prompt.prompt}
        <Input
          value={val}
          onChange={e => setVal(e.target.value)}
          placeholder={prompt.valueHint}
          autoComplete="off"
          data-testid={`context-input-${prompt.kind}`}
        />
      </label>
      <Button type="submit" variant="outline" size="sm" data-testid={`context-save-${prompt.kind}`}>
        Save
      </Button>
    </form>
  );
}

export function MoveRowCard({
  move,
  open,
  description,
  aboutMe,
  stateKey,
  approvedVersion,
  version,
  unchecked,
  onToggle,
  onDwell,
  onLeave,
  onContextAnswer,
  onPrepare,
  onEditPack,
  onReviewPack,
  onApprovePack,
  onCancelReview,
  onSkipPack,
  onMoved,
  onConfirmationSeen,
  onNoConfirmation,
  onConfirmWentThrough,
  onOutcome,
  onFeedbackRecorded,
}: {
  move: DirectionMove;
  open: boolean;
  description: string;
  aboutMe: AboutMe;
  stateKey: string;
  approvedVersion: number | null;
  version: number;
  unchecked: ReadonlyArray<string>;
  onToggle: () => void;
  onDwell: (move: DirectionMove) => void;
  onLeave: () => void;
  onContextAnswer: (kind: ContextualPrompt['kind'], value: string) => void;
  onPrepare: () => void;
  onEditPack: () => void;
  onReviewPack: () => void;
  onApprovePack: () => void;
  onCancelReview: () => void;
  onSkipPack: () => void;
  onMoved: (record: MoveRecord) => void;
  onConfirmationSeen: () => void;
  onNoConfirmation: () => void;
  onConfirmWentThrough: () => void;
  onOutcome: (outcome: 'declined' | 'nextStage' | 'waiting') => void;
  onFeedbackRecorded: (feedback: string) => void;
}) {
  const panelId = `move-panel-${move.id.replace(/[^a-zA-Z0-9_-]/g, '-')}`;
  const detailHeading = useRef<HTMLHeadingElement>(null);
  const prompt = contextualPromptFor(move, aboutMe);
  const packOpen = open && !stateKey.startsWith('destinationOpen');

  useEffect(() => {
    if (!open) return undefined;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && stateKey !== 'awaitingApproval') onToggle();
    };
    window.addEventListener('keydown', onKey);
    detailHeading.current?.focus({ preventScroll: true });
    return () => window.removeEventListener('keydown', onKey);
  }, [open, stateKey, onToggle]);

  return (
    <article
      className={open ? 'move-opened mb-3' : 'move-collapsed'}
      data-move-id={move.id}
      data-move-kind={move.kind}
      data-move-open={open ? 'true' : 'false'}
      data-likely-stale={move.likelyStale ? 'true' : 'false'}
      onMouseEnter={() => onDwell(move)}
      onMouseLeave={onLeave}
    >
      <button
        type="button"
        data-posting-id={move.id}
        data-testid="role-open"
        aria-expanded={open}
        aria-controls={panelId}
        className={
          open
            ? 'flex min-h-11 w-full cursor-pointer items-start justify-between gap-3 px-4 pb-4 pt-5 text-left sm:px-5 focus-visible:outline-2 focus-visible:outline-focus'
            : 'flex min-h-11 w-full cursor-pointer items-start justify-between gap-3 px-2 py-4 text-left focus-visible:outline-2 focus-visible:outline-focus'
        }
        onClick={onToggle}
        onFocus={() => onDwell(move)}
        onBlur={onLeave}
      >
        <span className="min-w-0 flex-1">
          <span className="block text-lg font-semibold leading-[1.3] tracking-[-0.01em] text-text break-words">{move.title}</span>
          <span className="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs tabular-nums text-muted" data-testid="move-meta">
            <span className="font-medium text-accent" data-testid="move-kind">{move.kindLabel}</span>
            <span aria-hidden="true">·</span>
            <span className={move.postedAt ? undefined : 'font-medium text-stale'} data-testid="move-posted">{postedLabel(move.postedAt)}</span>
            <span aria-hidden="true">·</span>
            <span data-testid="move-checked">{checkedLabel(move.checkedAt)}</span>
            {move.organisationName && (
              <>
                <span aria-hidden="true">·</span>
                <span>{move.organisationName}</span>
              </>
            )}
            {move.location && (
              <>
                <span aria-hidden="true">·</span>
                <span>{move.location}</span>
              </>
            )}
            {move.likelyStale && <Badge tone="stale" data-testid="likely-stale">Likely stale</Badge>}
          </span>
          <span className="mt-2.5 block text-md leading-[1.5] text-text text-pretty break-words" data-testid="move-reason">{move.reason}</span>
        </span>
        <span className="inline-flex min-h-11 min-w-11 shrink-0 items-center justify-center rounded-sm text-muted" aria-hidden="true">
          <svg viewBox="0 0 16 16" className={`size-4 ${open ? 'rotate-180' : ''}`}>
            <path d="M4 6l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        </span>
      </button>

      <div
        id={panelId}
        className="role-detail"
        data-open={open}
        inert={!open}
        data-testid={open ? 'role-detail' : undefined}
        data-rounding={open && move.trace ? move.trace.rounding : undefined}
      >
        {open && (
          <div className="border-t border-hairline px-4 pb-5 pt-4 sm:px-5">
            <h3 ref={detailHeading} tabIndex={-1} className="sr-only outline-none">
              Fit, gaps and next step
            </h3>
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 sm:gap-6">
              <div>
                <h4 className="text-xs font-semibold text-muted">What fits</h4>
                {move.fitPoints.length > 0 ? (
                  <ul className="mt-1.5 list-disc space-y-1.5 pl-4 text-sm text-text" data-testid="fit-points">
                    {move.fitPoints.map(point => <li key={point}>{point}</li>)}
                  </ul>
                ) : (
                  <p className="mt-1.5 text-sm text-muted" data-testid="fit-empty">
                    No overlap data for this move.
                  </p>
                )}
              </div>
              <div>
                <h4 className="text-xs font-semibold text-muted">Honest gaps</h4>
                <ul className="mt-1.5 list-disc space-y-1.5 pl-4 text-sm text-text">
                  {move.gaps.map(g => <li key={g}>{g}</li>)}
                </ul>
              </div>
            </div>
            {prompt && <ContextualPromptRow prompt={prompt} onSave={onContextAnswer} />}

            <div className="mt-4 flex flex-wrap items-center gap-x-3 gap-y-2.5">
              {!packOpen && (
                <Button type="button" data-testid="prepare-pack" onClick={onPrepare}>
                  Prepare pack
                </Button>
              )}
              {move.actionUrl && (
                <a
                  className="inline-flex min-h-11 items-center rounded-md border border-border bg-raised px-4 text-sm font-medium text-text hover:bg-surface focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
                  href={move.actionUrl}
                  target="_blank"
                  rel="noopener noreferrer"
                >
                  Open source ↗
                </a>
              )}
              {!packOpen && (
                <p className="min-w-0 flex-1 basis-56 text-sm text-muted" data-testid="next-step">
                  {move.approvalNote}
                </p>
              )}
            </div>

            {move.trace && (
              <details className="mt-4 rounded-md border border-hairline bg-surface px-3.5 py-2" data-testid="trace-details">
                <summary className="flex min-h-11 cursor-pointer items-center text-sm font-semibold text-text">
                  Scoring details
                </summary>
                <ul className="mt-2 grid gap-1 pb-2" data-testid="score-trace">
                  {move.trace.steps.map(s => (
                    <li key={s.factor} className="flex justify-between gap-3 text-sm">
                      <span>{s.detail}</span>
                      <span className="tabular-nums text-right">{pointsText(s.points)}</span>
                    </li>
                  ))}
                  {move.trace.rounding !== 0 && (
                    <li className="flex justify-between gap-3 text-sm" data-testid="trace-rounding">
                      <span>Rounding to steps of five</span>
                      <span className="tabular-nums text-right">{pointsText(move.trace.rounding)}</span>
                    </li>
                  )}
                  <li className="mt-1 flex justify-between gap-3 border-t border-hairline pt-2 text-sm font-semibold" data-testid="trace-shown">
                    <span>Shown score</span>
                    <span className="tabular-nums text-right">{move.trace.shown}</span>
                  </li>
                </ul>
              </details>
            )}

            {packOpen && (
              <DirectionPack
                description={description}
                move={move}
                stateKey={stateKey}
                approvedVersion={approvedVersion}
                version={version}
                unchecked={unchecked}
                onEdit={onEditPack}
                onReview={onReviewPack}
                onApprove={onApprovePack}
                onCancelReview={onCancelReview}
                onSkip={onSkipPack}
                onMoved={onMoved}
                onConfirmationSeen={onConfirmationSeen}
                onNoConfirmation={onNoConfirmation}
                onConfirmWentThrough={onConfirmWentThrough}
                onOutcome={onOutcome}
                onFeedbackRecorded={onFeedbackRecorded}
              />
            )}
          </div>
        )}
      </div>
    </article>
  );
}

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
      className="mt-3 flex flex-wrap items-end gap-2 rounded-md border border-hairline bg-bg px-3 py-3"
      onSubmit={e => {
        e.preventDefault();
        if (val.trim()) onSave(prompt.kind, val.trim());
      }}
    >
      <label className="grid min-w-0 flex-1 gap-1 text-xs text-text-muted">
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
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      detailHeading.current?.focus({ preventScroll: true });
    }
    return () => window.removeEventListener('keydown', onKey);
  }, [open, stateKey, onToggle]);

  return (
    <article
      className="rounded-lg border border-hairline bg-surface"
      data-move-id={move.id}
      data-move-kind={move.kind}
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
        className="flex min-h-11 w-full items-start justify-between gap-3 p-4 text-left focus-visible:outline-2 focus-visible:outline-accent"
        onClick={onToggle}
        onFocus={() => onDwell(move)}
        onBlur={onLeave}
      >
        <span className="min-w-0 flex-1">
          <span className="block text-base font-semibold text-text break-words">{move.title}</span>
          <span className="mt-1 flex flex-wrap items-center gap-x-1.5 gap-y-1 text-sm text-text-muted" data-testid="move-meta">
            <span data-testid="move-kind">{move.kindLabel}</span>
            <span aria-hidden="true">·</span>
            <span data-testid="move-posted">{postedLabel(move.postedAt)}</span>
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
            {move.likelyStale && <Badge tone="warn" data-testid="likely-stale">Likely stale</Badge>}
          </span>
          <span className="mt-2 block text-sm text-text break-words" data-testid="move-reason">{move.reason}</span>
        </span>
        <span className="flex shrink-0 items-center pt-1 text-text-muted" aria-hidden="true">
          <svg viewBox="0 0 16 16" className={`size-4 ${open ? 'rotate-180' : ''}`}>
            <path d="M3 6l5 5 5-5" fill="none" stroke="currentColor" strokeWidth="1.5" />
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
          <div className="border-t border-hairline px-4 pb-4 pt-3">
            <h3 ref={detailHeading} tabIndex={-1} className="text-base font-semibold text-text outline-none">
              Fit, gaps and next step
            </h3>
            <p className="mt-2 text-sm text-text" data-testid="next-step">{move.approvalNote}</p>
            <ul className="mt-2 grid gap-1 text-sm text-text-muted">
              {move.gaps.map(g => <li key={g}>{g}</li>)}
            </ul>
            {prompt && <ContextualPromptRow prompt={prompt} onSave={onContextAnswer} />}

            <div className="mt-3 flex flex-wrap items-center gap-3">
              {!packOpen && (
                <Button type="button" data-testid="prepare-pack" onClick={onPrepare}>
                  Prepare pack
                </Button>
              )}
              {move.actionUrl && (
                <a
                  className="inline-flex min-h-11 items-center text-sm text-text underline focus-visible:outline-2 focus-visible:outline-accent"
                  href={move.actionUrl}
                  target="_blank"
                  rel="noopener noreferrer"
                >
                  Open source
                </a>
              )}
            </div>

            {move.trace && (
              <details className="mt-4 rounded-md border border-border px-3 py-2" data-testid="trace-details">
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

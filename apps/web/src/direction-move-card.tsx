import { useEffect, useRef, useState } from 'react';
import { regionUnknown } from '../../../packages/core/src/index.ts';
import {
  checkedLabel,
  contextualPromptFor,
  plainPlaceText,
  postedLine,
  type ContextualPrompt,
  type DirectionMove,
  type PackField,
} from './direction-data.ts';
import type { MoveRecord } from './direction-machine.ts';
import type { AboutMe } from './tracking-store.ts';
import { DirectionPack } from './direction-pack.tsx';
import { LocaleHintPanel } from './locale-hint-panel.tsx';
import type { HintLocale } from './locale-hint.ts';
import { Badge, Button, Input } from './ui/index.ts';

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
        <span className="block whitespace-nowrap" data-testid={`context-prompt-text-${prompt.kind}`}>{prompt.prompt}</span>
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
  moves,
  outside,
  placeLabel,
  hintCountry,
  stateKey,
  approvedVersion,
  version,
  unchecked,
  restoredFields,
  onToggle,
  onDwell,
  onLeave,
  onContextAnswer,
  onHintCountry,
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
  moves: ReadonlyArray<DirectionMove>;
  outside: boolean;
  placeLabel: string | null;
  hintCountry: HintLocale | null;
  stateKey: string;
  approvedVersion: number | null;
  version: number;
  unchecked: ReadonlyArray<string>;
  restoredFields?: ReadonlyArray<PackField> | undefined;
  onToggle: () => void;
  onDwell: (move: DirectionMove) => void;
  onLeave: () => void;
  onContextAnswer: (kind: ContextualPrompt['kind'], value: string) => void;
  onHintCountry: (locale: HintLocale) => void;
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
  const prompt = contextualPromptFor(move, aboutMe, description, moves);
  const unknownRemote = move.remote === 'remote' && regionUnknown(move.region);
  const packOpen = open && !stateKey.startsWith('destinationOpen');
  const posted = postedLine(move.title, move.postedAt);

  useEffect(() => {
    if (!open) return undefined;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && stateKey !== 'awaitingApproval') onToggle();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, stateKey, onToggle]);

  useEffect(() => {
    if (!open) return undefined;
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      detailHeading.current?.focus({ preventScroll: true });
    }
    return undefined;
  }, [open]);

  return (
    <article
      className={outside ? 'umber-rule rounded-lg border border-hairline bg-surface' : 'rounded-lg border border-hairline bg-surface'}
      data-move-id={move.id}
      data-outside-place={outside ? 'true' : 'false'}
      data-move-kind={move.kind}
      data-likely-stale={move.likelyStale ? 'true' : 'false'}
      onMouseEnter={() => onDwell(move)}
      onMouseLeave={onLeave}
    >
      <div className="p-4">
        <button
          type="button"
          data-posting-id={move.id}
          data-testid="role-open"
          aria-expanded={open}
          aria-controls={panelId}
          className="flex min-h-11 w-full items-start justify-between gap-3 text-left focus-visible:outline-2 focus-visible:outline-accent"
          onClick={onToggle}
          onFocus={() => onDwell(move)}
          onBlur={onLeave}
        >
          <span className="min-w-0 flex-1 text-base font-semibold text-text break-words">{move.title}</span>
          <span className="flex shrink-0 items-center pt-1 text-text-muted" aria-hidden="true">
            <svg viewBox="0 0 16 16" className={`size-4 ${open ? 'rotate-180' : ''}`}>
              <path d="M3 6l5 5 5-5" fill="none" stroke="currentColor" strokeWidth="1.5" />
            </svg>
          </span>
        </button>
        <div className="mt-1 flex flex-wrap items-center gap-x-1.5 gap-y-1 text-sm text-text-muted" data-testid="move-meta">
          <span data-testid="move-kind">{move.kindLabel}</span>
          <span aria-hidden="true">·</span>
          <span data-testid="move-posted" className={`max-w-full min-w-0 tabular-nums${posted.umber ? ' umber-rule' : ''}`}>{posted.text}</span>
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
              <span>{plainPlaceText(move.location)}</span>
            </>
          )}
          {move.likelyStale && <Badge tone="warn" data-testid="likely-stale">Likely stale</Badge>}
        </div>
        {open && (
          <LocaleHintPanel
            kind={move.kind}
            description={description}
            aboutMe={aboutMe}
            chosen={hintCountry}
            onChoose={onHintCountry}
          />
        )}
        <p className="mt-2 text-sm text-text break-words" data-testid="move-reason">{move.reason}</p>
      </div>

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
            {unknownRemote && (
              <p className="umber-rule mt-2 px-3 py-2 text-sm" data-testid="remote-region-unknown">
                Where you can work from: Unknown.
              </p>
            )}
            {outside && placeLabel && (
              <p className="umber-rule mt-2 px-3 py-2 text-sm" data-testid="outside-place-note">
                Outside {placeLabel}.
              </p>
            )}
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

            {packOpen && (
              <DirectionPack
                description={description}
                move={move}
                stateKey={stateKey}
                approvedVersion={approvedVersion}
                version={version}
                unchecked={unchecked}
                restoredFields={restoredFields}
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

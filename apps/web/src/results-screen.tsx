import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { createActor } from 'xstate';
import {
  findPii,
  MAX_CHARS,
  MIN_CHARS,
  redactPii,
  type PublicPool,
} from '../../../packages/core/src/index.ts';
import { defaultConnectorRegistry, type ConnectorRegistry } from './connectors.ts';
import {
  buildDirectionPlan,
  buildMovePack,
  checkedDateText,
  deriveFallbackMoves,
  dwellSummary,
  formatShortDate,
  KIND_META,
  postedDateText,
  type DirectionMove,
  type DirectionPlan,
  type FlaggedMove,
} from './direction-data.ts';
import {
  DESTINATION_KINDS,
  directionMachine,
  serializeDirectionState,
  STAGE_LABELS,
  stageOfState,
  type DestinationKind,
  type MoveRecord,
} from './direction-machine.ts';
import {
  deleteLocalRecords,
  EMPTY_ABOUT_ME,
  isLocalSaveOptedIn,
  loadLocalAboutMe,
  loadLocalRecords,
  saveLocalAboutMe,
  saveLocalRecords,
  serializeLocalExport,
  setLocalSaveOptIn,
  type AboutMe,
  type TrackedMoveRecord,
  type TrackOutcome,
} from './local-store.ts';
import { Alert, Badge, Button, Input, Stack, Textarea } from './ui/index.ts';

const FLAGGED_PAGE_SIZE = 5;

const points = (n: number): string => (n > 0 ? `+${n}` : String(n));

const parseCommaList = (raw: string): string[] =>
  [...new Set(raw.split(',').map(s => s.trim()).filter(Boolean))];

const prefersReducedMotion = (): boolean =>
  typeof window !== 'undefined' && typeof window.matchMedia === 'function'
    ? window.matchMedia('(prefers-reduced-motion: reduce)').matches
    : false;

const withViewTransition = (fn: () => void): void => {
  const doc = typeof document !== 'undefined' ? (document as Document & { startViewTransition?: (cb: () => void) => unknown }) : null;
  if (!prefersReducedMotion() && doc && typeof doc.startViewTransition === 'function') {
    doc.startViewTransition(fn);
  } else {
    fn();
  }
};

async function copyPlainText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // fall through to textarea fallback
  }
  try {
    const area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.left = '-9999px';
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand('copy');
    area.remove();
    return ok;
  } catch {
    return false;
  }
}

function queryOverrides(): { disabledBundledKinds: Set<DestinationKind>; emptyMarket: boolean } {
  if (typeof window === 'undefined') return { disabledBundledKinds: new Set(), emptyMarket: false };
  const params = new URLSearchParams(window.location.search);
  const emptyMarket = params.get('empty-market') === '1';
  const rawKinds = (params.get('empty-type') ?? '').split(',').map(s => s.trim()).filter(Boolean);
  const disabledBundledKinds = new Set<DestinationKind>();
  for (const k of rawKinds) {
    if ((DESTINATION_KINDS as ReadonlyArray<string>).includes(k)) {
      disabledBundledKinds.add(k as DestinationKind);
    }
  }
  return { disabledBundledKinds, emptyMarket };
}

function StageLine({ currentState }: { currentState: string }) {
  const current = stageOfState(currentState);
  const currentIdx = STAGE_LABELS.findIndex(s => s.key === current);
  return (
    <nav aria-label="Progress" data-testid="stage-line" className="min-w-0">
      <ol className="flex flex-wrap items-center gap-x-2.5 gap-y-2 text-xs text-text-muted">
        {STAGE_LABELS.map((stage, i) => {
          const active = i === currentIdx;
          const done = i < currentIdx;
          return (
            <li key={stage.key} aria-current={active ? 'step' : undefined} className="inline-flex items-center gap-1.5">
              <span
                aria-hidden="true"
                className={
                  active
                    ? 'inline-block size-2.5 rounded-pill bg-accent'
                    : done
                      ? 'inline-block size-2 rounded-pill border border-accent bg-surface'
                      : 'inline-block size-2 rounded-pill border border-border bg-transparent'
                }
              />
              <span className={active ? 'text-text underline decoration-accent decoration-2 underline-offset-4' : ''}>{stage.label}</span>
              {i < STAGE_LABELS.length - 1 && <span aria-hidden="true" className="text-text-muted">·</span>}
            </li>
          );
        })}
      </ol>
    </nav>
  );
}

function ContextualMovePrompt({
  move,
  aboutMe,
  onSave,
}: {
  move: DirectionMove;
  aboutMe: AboutMe;
  onSave: (patch: Partial<AboutMe>) => void;
}) {
  const [cityInput, setCityInput] = useState(aboutMe.cities.join(', '));
  const [rightsInput, setRightsInput] = useState(aboutMe.workAuthorizedIn.join(', '));
  const [sponsorInput, setSponsorInput] = useState(aboutMe.needsSponsorship);
  const [langInput, setLangInput] = useState(aboutMe.languages.join(', '));

  const showCity = move.needsCityCheck && aboutMe.cities.length === 0;
  const showRights = move.needsWorkRightsCheck && aboutMe.workAuthorizedIn.length === 0 && !aboutMe.needsSponsorship;
  const showLang = move.needsLanguageCheck && aboutMe.languages.length === 0;

  if (!showCity && !showRights && !showLang) return null;

  return (
    <div className="rounded-md border border-border bg-bg p-3" data-testid="contextual-prompt">
      {showCity && (
        <div className="flex flex-wrap items-end gap-2">
          <label className="grid min-w-0 flex-1 gap-1 text-xs text-text-muted">
            On-site move: which cities can you work in?
            <Input
              value={cityInput}
              onChange={e => setCityInput(e.target.value)}
              placeholder="e.g. Berlin, Stockholm"
              autoComplete="off"
              data-testid="move-city-input"
            />
          </label>
          <Button
            type="button"
            variant="outline"
            size="sm"
            data-testid="move-city-save"
            onClick={() => onSave({ cities: parseCommaList(cityInput) })}
          >
            Save
          </Button>
        </div>
      )}
      {!showCity && showRights && (
        <div className="flex flex-wrap items-end gap-2">
          <label className="grid min-w-0 flex-1 gap-1 text-xs text-text-muted">
            Work rights ({move.region}): where can you work now?
            <Input
              value={rightsInput}
              onChange={e => setRightsInput(e.target.value)}
              placeholder="e.g. SE, EU"
              autoComplete="off"
              data-testid="move-rights-input"
            />
          </label>
          <label className="flex min-h-11 items-center gap-2 text-xs text-text">
            <input
              type="checkbox"
              className="size-4 accent-text"
              checked={sponsorInput}
              onChange={e => setSponsorInput(e.target.checked)}
              data-testid="move-sponsor-input"
            />
            Need sponsorship
          </label>
          <Button
            type="button"
            variant="outline"
            size="sm"
            data-testid="move-rights-save"
            onClick={() => onSave({ workAuthorizedIn: parseCommaList(rightsInput), needsSponsorship: sponsorInput })}
          >
            Save
          </Button>
        </div>
      )}
      {!showCity && !showRights && showLang && (
        <div className="flex flex-wrap items-end gap-2">
          <label className="grid min-w-0 flex-1 gap-1 text-xs text-text-muted">
            Language required ({move.requiredLanguages.join(', ')}): languages you work in?
            <Input
              value={langInput}
              onChange={e => setLangInput(e.target.value)}
              placeholder="e.g. English, Swedish"
              autoComplete="off"
              data-testid="move-lang-input"
            />
          </label>
          <Button
            type="button"
            variant="outline"
            size="sm"
            data-testid="move-lang-save"
            onClick={() => onSave({ languages: parseCommaList(langInput) })}
          >
            Save
          </Button>
        </div>
      )}
    </div>
  );
}

function MoveRow({
  move,
  open,
  directionState,
  approvedCurrent,
  description,
  aboutMe,
  userNote,
  onChangeNote,
  registry,
  onToggle,
  onHover,
  onSaveAboutMe,
  onPrepare,
  onReview,
  onApprove,
  onEditPack,
  onSkip,
  onMoved,
  onConfirmation,
  onOutcome,
  onRecordFeedback,
}: {
  move: DirectionMove;
  open: boolean;
  directionState: string;
  approvedCurrent: boolean;
  description: string;
  aboutMe: AboutMe;
  userNote: string;
  onChangeNote: (val: string) => void;
  registry: ConnectorRegistry;
  onToggle: () => void;
  onHover: (move: DirectionMove) => void;
  onSaveAboutMe: (patch: Partial<AboutMe>) => void;
  onPrepare: () => void;
  onReview: () => void;
  onApprove: () => void;
  onEditPack: () => void;
  onSkip: () => void;
  onMoved: (record: MoveRecord) => void;
  onConfirmation: (seen: boolean) => void;
  onOutcome: (outcome: 'nextStage' | 'waiting' | 'declined') => void;
  onRecordFeedback: (feedback: string) => void;
}) {
  const panelId = `move-panel-${move.id.replace(/[^a-zA-Z0-9_-]/g, '-')}`;
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [feedbackDraft, setFeedbackDraft] = useState('');
  const meta = KIND_META[move.kind];
  const pack = useMemo(
    () => (open ? buildMovePack(move, description, userNote, registry) : null),
    [open, move, description, userNote, registry],
  );

  useEffect(() => {
    if (!open) return undefined;
    if (prefersReducedMotion()) headingRef.current?.focus();
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') onToggle(); };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onToggle]);

  const metaParts: string[] = [
    meta.label,
    postedDateText(move.postedAt),
    checkedDateText(move.checkedAt),
  ];
  if (move.organisationName) metaParts.push(move.organisationName);
  if (move.location) metaParts.push(move.location);

  const inPackFlow =
    directionState === 'packPreview' ||
    directionState === 'awaitingApproval' ||
    directionState === 'approved' ||
    directionState === 'moved' ||
    directionState === 'needsCheck' ||
    directionState === 'watching' ||
    directionState === 'waiting' ||
    directionState === 'declined' ||
    directionState === 'nextStage' ||
    directionState === 'captured';

  return (
    <article
      className="reveal rounded-lg border border-border bg-surface"
      data-move-kind={move.kind}
      data-likely-stale={move.likelyStale ? 'true' : 'false'}
    >
      <button
        type="button"
        data-posting-id={move.id}
        data-testid="role-open"
        aria-expanded={open}
        aria-controls={panelId}
        onMouseEnter={() => onHover(move)}
        onFocus={() => onHover(move)}
        className="flex min-h-11 w-full items-start justify-between gap-3 rounded-lg p-4 text-left focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
        onClick={onToggle}
      >
        <span className="min-w-0 flex-1 break-words">
          <span className="block text-base font-semibold text-text">{move.title}</span>
          <span className="mt-1 block text-sm text-text-muted" data-testid="move-facts">
            {metaParts.join(' · ')}
          </span>
          <span className="mt-1.5 block text-sm text-text" data-testid="move-reason">{move.reason}</span>
          {move.likelyStale && (
            <span className="mt-2 inline-block">
              <Badge tone="warn" data-testid="likely-stale-badge">Likely stale</Badge>
            </span>
          )}
        </span>
        <span className="flex shrink-0 items-center gap-2 pt-0.5 text-xs text-text-muted">
          <span>{open ? 'Close' : 'Open'}</span>
          <svg aria-hidden="true" viewBox="0 0 16 16" className={`size-4 text-text-muted ${open ? 'rotate-180' : ''}`}>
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
        data-open-kind={open ? move.kind : undefined}
        data-rounding={open && move.trace ? move.trace.rounding : undefined}
      >
        {open && pack && (
          <div className="grid gap-4 border-t border-hairline px-4 py-4">
            <h3 ref={headingRef} tabIndex={-1} className="sr-only outline-none">
              Details for {move.title}
            </h3>

            <ContextualMovePrompt move={move} aboutMe={aboutMe} onSave={onSaveAboutMe} />

            <div className="grid gap-3">
              <div>
                <p className="text-xs font-semibold text-text-muted">Why it fits</p>
                <ul className="mt-1 grid gap-1 text-sm text-text">
                  {move.fitReasons.map(r => <li key={r}>{r}</li>)}
                </ul>
              </div>

              <div>
                <p className="text-xs font-semibold text-text-muted">Gaps to check</p>
                <ul className="mt-1 grid gap-1 text-sm text-text-muted">
                  {pack.gaps.map(g => <li key={g}>{g}</li>)}
                </ul>
              </div>

              <div>
                <p className="text-xs font-semibold text-text-muted">Research</p>
                {pack.researchFacts.length > 0 && (
                  <ul className="mt-1 grid gap-1 text-sm text-text">
                    {pack.researchFacts.map(f => <li key={f}>{f}</li>)}
                  </ul>
                )}
                <ul className="mt-1 grid gap-1 text-sm text-text-muted" data-testid="research-unchecked">
                  {pack.unchecked.map(u => <li key={u}>{u}</li>)}
                </ul>
              </div>

              {move.trace && (
                <details className="rounded-md border border-hairline bg-bg px-3 py-2" data-testid="score-trace-details">
                  <summary className="flex min-h-11 cursor-pointer items-center text-xs font-semibold text-text-muted focus-visible:outline-2 focus-visible:outline-accent">
                    Match breakdown
                  </summary>
                  <ul className="mt-2 grid gap-1 pb-2" data-testid="score-trace">
                    {move.trace.steps.map(s => (
                      <li key={s.factor} className="flex justify-between gap-3 text-sm">
                        <span>{s.detail}</span>
                        <span className="tabular-nums text-right">{points(s.points)}</span>
                      </li>
                    ))}
                    {move.trace.rounding !== 0 && (
                      <li className="flex justify-between gap-3 text-sm" data-testid="trace-rounding">
                        <span>Rounding to steps of five</span>
                        <span className="tabular-nums text-right">{points(move.trace.rounding)}</span>
                      </li>
                    )}
                    <li className="mt-1 flex justify-between gap-3 border-t border-hairline pt-2 text-sm font-semibold" data-testid="trace-shown">
                      <span>Shown score</span>
                      <span className="tabular-nums text-right">{move.trace.shown}</span>
                    </li>
                  </ul>
                </details>
              )}
            </div>

            {directionState.startsWith('destinationOpen') && (
              <div className="flex flex-wrap items-center gap-3 pt-1">
                <Button type="button" data-testid="prepare-pack" onClick={onPrepare}>
                  Prepare pack
                </Button>
                {move.linkUrl && (
                  <a
                    className="inline-flex min-h-11 items-center text-sm text-accent underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
                    href={move.linkUrl}
                    target="_blank"
                    rel="noopener noreferrer"
                    data-testid="next-step"
                  >
                    {meta.openActionLabel}
                  </a>
                )}
              </div>
            )}

            {inPackFlow && (
              <div className="grid gap-4 border-t border-hairline pt-4" data-testid="move-pack">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <p className="text-base font-semibold text-text">Pack preview</p>
                  <span className="text-xs text-text-muted" role="status" aria-live="polite" data-testid="copy-status">
                    {copiedId ? 'Copied plain text' : ''}
                  </span>
                </div>

                <div className="grid gap-3">
                  {pack.fields.map(field => (
                    <div key={field.id} className="grid gap-2 rounded-md border border-hairline bg-bg p-3" data-testid={`pack-field-${field.id}`}>
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <span className="text-xs font-semibold text-text-muted">{field.label}</span>
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          data-testid={`copy-field-${field.id}`}
                          aria-label={field.copyLabel}
                          onClick={() => {
                            void copyPlainText(field.text).then(ok => {
                              if (ok) setCopiedId(field.id);
                            });
                          }}
                        >
                          {field.copyLabel}
                        </Button>
                      </div>
                      <pre className="m-0 whitespace-pre-wrap break-words font-sans text-sm text-text" data-testid={`pack-value-${field.id}`}>
                        {field.text}
                      </pre>
                    </div>
                  ))}
                </div>

                <label className="grid gap-1 text-xs font-semibold text-text-muted">
                  Edit your notes (editing clears approval)
                  <Textarea
                    value={userNote}
                    rows={3}
                    className="min-h-24"
                    onChange={e => {
                      onChangeNote(e.target.value);
                      if (directionState === 'approved' || directionState === 'awaitingApproval') onEditPack();
                    }}
                    placeholder="Add or adjust points in your own words"
                    data-testid="pack-note-input"
                  />
                </label>

                {directionState === 'packPreview' && (
                  <div className="flex flex-wrap items-center gap-3">
                    <Button type="button" data-testid="review-pack" onClick={onReview}>
                      Review for approval
                    </Button>
                    <Button type="button" variant="outline" onClick={onToggle}>
                      Close
                    </Button>
                  </div>
                )}

                {directionState === 'awaitingApproval' && (
                  <div className="grid gap-3 rounded-md border border-border bg-bg p-3" data-testid="approval-step">
                    <p className="text-sm font-semibold text-text">Your approval</p>
                    <p className="text-sm text-text-muted">{meta.approvalLead}</p>
                    <div className="flex flex-wrap items-center gap-2">
                      <Button type="button" data-testid="approve-pack" onClick={onApprove}>
                        Approve pack
                      </Button>
                      <Button type="button" variant="outline" data-testid="edit-before-approve" onClick={onEditPack}>
                        Change pack
                      </Button>
                      <Button type="button" variant="ghost" data-testid="skip-move" onClick={onSkip}>
                        Skip
                      </Button>
                    </div>
                  </div>
                )}

                {directionState === 'approved' && approvedCurrent && (
                  <div className="m-0.5 grid gap-3 rounded-md bg-bg p-4 ring-2 ring-accent ring-offset-2 ring-offset-surface" data-testid="handoff-ring">
                    <p className="text-sm font-semibold text-text" data-testid="handoff-instruction">{meta.handoffText}</p>
                    <div className="flex flex-wrap items-center gap-3">
                      {move.linkUrl && (
                        <a
                          className="inline-flex min-h-11 items-center rounded-md bg-accent px-4 text-sm font-semibold text-text-on-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
                          href={move.linkUrl}
                          target="_blank"
                          rel="noopener noreferrer"
                          data-testid="handoff-link"
                        >
                          {meta.openActionLabel}
                        </a>
                      )}
                      <Button type="button" variant="outline" data-testid="mark-moved-person" onClick={() => onMoved('personWord')}>
                        {meta.markMovedLabel}
                      </Button>
                      <Button type="button" variant="outline" data-testid="mark-moved-confirm" onClick={() => onMoved('destinationConfirmation')}>
                        Confirmation received
                      </Button>
                      <Button type="button" variant="ghost" data-testid="edit-after-approve" onClick={onEditPack}>
                        Edit pack
                      </Button>
                    </div>
                  </div>
                )}

                {directionState === 'moved' && (
                  <div className="grid gap-3 rounded-md border border-border bg-bg p-3" data-testid="moved-step">
                    <p className="text-sm font-semibold text-text">Move recorded. Did you receive a confirmation?</p>
                    <div className="flex flex-wrap gap-2">
                      <Button type="button" variant="outline" data-testid="confirm-seen" onClick={() => onConfirmation(true)}>
                        Yes, confirmation seen
                      </Button>
                      <Button type="button" variant="outline" data-testid="no-confirmation" onClick={() => onConfirmation(false)}>
                        Not yet
                      </Button>
                    </div>
                  </div>
                )}

                {directionState === 'needsCheck' && (
                  <div className="grid gap-3 rounded-md border border-border bg-bg p-3" data-testid="needs-check-step">
                    <p className="text-sm text-text">No confirmation recorded yet. Confirm once you see it.</p>
                    <div>
                      <Button type="button" variant="outline" data-testid="confirm-later" onClick={() => onConfirmation(true)}>
                        Confirm received
                      </Button>
                    </div>
                  </div>
                )}

                {(directionState === 'watching' || directionState === 'waiting') && (
                  <div className="grid gap-3 rounded-md border border-border bg-bg p-3" data-testid="track-step">
                    <p className="text-sm font-semibold text-text">
                      {directionState === 'waiting' ? 'Waiting for a reply' : 'Watching for an outcome'}
                    </p>
                    <div className="flex flex-wrap gap-2">
                      <Button type="button" variant="outline" data-testid="outcome-next-stage" onClick={() => onOutcome('nextStage')}>
                        Next stage
                      </Button>
                      {directionState === 'watching' && (
                        <Button type="button" variant="outline" data-testid="outcome-waiting" onClick={() => onOutcome('waiting')}>
                          No reply yet
                        </Button>
                      )}
                      <Button type="button" variant="outline" data-testid="outcome-declined" onClick={() => onOutcome('declined')}>
                        Declined
                      </Button>
                    </div>
                  </div>
                )}

                {directionState === 'declined' && (
                  <div className="grid gap-2 rounded-md border border-border bg-bg p-3" data-testid="declined-step">
                    <label className="grid gap-1 text-xs font-semibold text-text-muted">
                      Optional note to keep for next time (stays on your device)
                      <Input
                        value={feedbackDraft}
                        onChange={e => setFeedbackDraft(e.target.value)}
                        placeholder="e.g. Wanted more production Rust"
                        autoComplete="off"
                        data-testid="feedback-input"
                      />
                    </label>
                    <div>
                      <Button type="button" variant="outline" data-testid="record-feedback" onClick={() => onRecordFeedback(feedbackDraft)}>
                        Save note
                      </Button>
                    </div>
                  </div>
                )}

                {(directionState === 'nextStage' || directionState === 'captured') && (
                  <Alert tone="info" data-testid="outcome-done">
                    {directionState === 'nextStage' ? 'Recorded: next stage.' : 'Recorded: feedback kept for your next move.'}
                  </Alert>
                )}
              </div>
            )}
          </div>
        )}
      </div>
    </article>
  );
}

export default function ResultsScreen({
  pool,
  registry = defaultConnectorRegistry,
}: {
  pool: PublicPool;
  registry?: ConnectorRegistry;
}) {
  const [actor, setActor] = useState(() => createActor(directionMachine).start());
  const [snap, setSnap] = useState(() => actor.getSnapshot());
  useEffect(() => {
    setSnap(actor.getSnapshot());
    const sub = actor.subscribe(s => setSnap(s));
    return () => { sub.unsubscribe(); actor.stop(); };
  }, [actor]);

  const directionState = serializeDirectionState(snap.value);
  const overrides = useMemo(queryOverrides, []);

  const [description, setDescription] = useState('');
  const [pastedTarget, setPastedTarget] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const [openId, setOpenId] = useState<string | null>(null);
  const [dwellText, setDwellText] = useState('');
  const [flaggedOpen, setFlaggedOpen] = useState(false);
  const [flaggedPage, setFlaggedPage] = useState(0);
  const [keptFlaggedIds, setKeptFlaggedIds] = useState<Set<string>>(() => new Set());
  const [droppedFlaggedIds, setDroppedFlaggedIds] = useState<Set<string>>(() => new Set());
  const [notesByMove, setNotesByMove] = useState<Record<string, string>>({});

  // Opt-in local storage state (never writes unless optedIn is true)
  const [optedIn, setOptedIn] = useState<boolean>(() => isLocalSaveOptedIn());
  const [aboutMe, setAboutMe] = useState<AboutMe>(() => (isLocalSaveOptedIn() ? loadLocalAboutMe() : { ...EMPTY_ABOUT_ME, cities: [], workAuthorizedIn: [], languages: [] }));
  const [trackedRecords, setTrackedRecords] = useState<TrackedMoveRecord[]>(() => (isLocalSaveOptedIn() ? loadLocalRecords() : []));
  const [exportPreview, setExportPreview] = useState<string | null>(null);

  // About-me editable draft fields
  const [aboutCities, setAboutCities] = useState(() => aboutMe.cities.join(', '));
  const [aboutRights, setAboutRights] = useState(() => aboutMe.workAuthorizedIn.join(', '));
  const [aboutSponsor, setAboutSponsor] = useState(() => aboutMe.needsSponsorship);
  const [aboutLangs, setAboutLangs] = useState(() => aboutMe.languages.join(', '));
  const [aboutOpen, setAboutOpen] = useState(false);

  const [plan, setPlan] = useState<DirectionPlan | null>(null);
  const [shownType, setShownType] = useState<DestinationKind | 'all'>('all');

  const pii = useMemo(() => [...new Set(findPii(`${description}\n${pastedTarget}`).map(s => s.pii))], [description, pastedTarget]);

  const computeAndTransition = useCallback((
    desc: string,
    nextAbout: AboutMe,
    nextTracked: ReadonlyArray<TrackedMoveRecord>,
    nextKept: ReadonlySet<string>,
    nextDropped: ReadonlySet<string>,
    kindToKeep: DestinationKind | 'all',
    restartFlow: boolean,
  ) => {
    const built = buildDirectionPlan({
      description: desc,
      pastedTarget,
      pool,
      aboutMe: nextAbout,
      trackedRecords: nextTracked,
      keptFlaggedIds: nextKept,
      droppedFlaggedIds: nextDropped,
      registry,
      disabledBundledKinds: overrides.disabledBundledKinds,
      emptyMarket: overrides.emptyMarket,
    });
    setPlan(built);
    if (restartFlow) {
      if (serializeDirectionState(actor.getSnapshot().value) !== 'ask') {
        actor.send({ type: 'BACK' });
        actor.send({ type: 'EDIT' });
      }
      actor.send({ type: 'DESCRIBE', text: desc });
      actor.send({
        type: 'POINTED',
        destinations: built.moves.length,
        marketUsable: built.marketUsable,
        moves: built.moves,
      });
      if (kindToKeep !== 'all') {
        actor.send({ type: 'SHOW_TYPE', kind: kindToKeep });
      }
      setShownType(kindToKeep);
    }
    return built;
  }, [actor, overrides, pastedTarget, pool, registry]);

  const resetToResults = useCallback((targetPlan: DirectionPlan, targetKind: DestinationKind | 'all') => {
    const cur = serializeDirectionState(actor.getSnapshot().value);
    if (cur.startsWith('destinationOpen') || cur === 'packPreview' || cur === 'dropped') {
      actor.send({ type: 'BACK' });
      return;
    }
    if (cur === 'flagged') {
      actor.send({ type: 'HE_DROPS' });
      return;
    }
    if (cur === 'results' || cur === 'alternatives') return;
    // For terminal or post-move states, re-enter cleanly via a fresh describe/pointed cycle on the actor?
    // Since XState actors stop at terminal states, keep tracking in state and navigate back via UI state.
    if (cur === 'awaitingApproval' || cur === 'approved') {
      actor.send({ type: 'HE_CHANGES' });
      actor.send({ type: 'BACK' });
      return;
    }
    void targetPlan;
    void targetKind;
  }, [actor]);

  const handleFind = () => {
    if (description.trim().length < MIN_CHARS) {
      setError(`At least ${MIN_CHARS} characters.`);
      return;
    }
    if (pii.length > 0) {
      setError('This looks like personal details. Matching does not need them.');
      return;
    }
    setError(null);
    setMore(false);
    setOpenId(null);
    setFlaggedPage(0);
    computeAndTransition(description, aboutMe, trackedRecords, keptFlaggedIds, droppedFlaggedIds, 'all', true);
  };

  const handleChangeQuestion = () => {
    withViewTransition(() => {
      setOpenId(null);
      setPlan(null);
      setDwellText('');
      const fresh = createActor(directionMachine).start();
      setActor(fresh);
    });
  };

  const handleSelectType = (kind: DestinationKind | 'all') => {
    if (!plan) return;
    withViewTransition(() => {
      if (openId) {
        resetToResults(plan, shownType);
        setOpenId(null);
      }
      setShownType(kind);
      setMore(false);
      const cur = serializeDirectionState(actor.getSnapshot().value);
      if (cur === 'results' || cur === 'alternatives') {
        actor.send({ type: 'SHOW_TYPE', kind });
      } else {
        const fresh = createActor(directionMachine).start();
        fresh.send({ type: 'DESCRIBE', text: description });
        fresh.send({
          type: 'POINTED',
          destinations: plan.moves.length,
          marketUsable: plan.marketUsable,
          moves: plan.moves,
        });
        fresh.send({ type: 'SHOW_TYPE', kind });
        setActor(fresh);
      }
    });
  };

  const visibleMoves = useMemo(() => {
    if (!plan) return [];
    if (shownType === 'all') return plan.moves;
    return plan.moves.filter(m => m.kind === shownType);
  }, [plan, shownType]);

  const alternativesForView = useMemo(() => {
    if (!plan) return [];
    if (shownType === 'all') return plan.alternatives;
    const fromOtherTypes = plan.moves.filter(m => m.kind !== shownType).slice(0, 3);
    if (fromOtherTypes.length > 0) return fromOtherTypes;
    return deriveFallbackMoves(description, plan.checkedAt, shownType);
  }, [plan, shownType, description]);

  const isAlternatives = directionState === 'alternatives' || (plan !== null && visibleMoves.length === 0);
  const displayList = isAlternatives ? alternativesForView : (more ? visibleMoves : visibleMoves.slice(0, 3));

  const openMove = (move: DirectionMove, viaFlaggedKeep = false) => {
    withViewTransition(() => {
      if (openId === move.id) {
        if (plan) resetToResults(plan, shownType);
        setOpenId(null);
        return;
      }
      if (openId && plan) resetToResults(plan, shownType);
      const cur = serializeDirectionState(actor.getSnapshot().value);
      let targetActor = actor;
      if (cur !== 'results' && cur !== 'alternatives') {
        targetActor = createActor(directionMachine).start();
        targetActor.send({ type: 'DESCRIBE', text: description });
        targetActor.send({
          type: 'POINTED',
          destinations: plan?.moves.length ?? 0,
          marketUsable: plan?.marketUsable ?? false,
          moves: plan?.moves ?? [],
        });
        if (shownType !== 'all') targetActor.send({ type: 'SHOW_TYPE', kind: shownType });
        setActor(targetActor);
      }
      targetActor.send({ type: 'PICK', id: move.id, kind: move.kind });
      if (viaFlaggedKeep) {
        targetActor.send({ type: 'SCREEN_FLAG', reason: 'person-decision' });
        targetActor.send({ type: 'HE_KEEPS' });
      } else {
        targetActor.send({ type: 'SCREEN_PASS' });
      }
      setOpenId(move.id);
    });
  };

  const handleKeepFlagged = (item: FlaggedMove) => {
    const nextKept = new Set(keptFlaggedIds);
    nextKept.add(item.id);
    setKeptFlaggedIds(nextKept);
    const updated = computeAndTransition(description, aboutMe, trackedRecords, nextKept, droppedFlaggedIds, shownType, false);
    setPlan(updated);
    openMove(item.move, true);
  };

  const handleDropFlagged = (item: FlaggedMove) => {
    const nextDropped = new Set(droppedFlaggedIds);
    nextDropped.add(item.id);
    setDroppedFlaggedIds(nextDropped);
    computeAndTransition(description, aboutMe, trackedRecords, keptFlaggedIds, nextDropped, shownType, false);
  };

  const handleSaveAboutMe = (patch: Partial<AboutMe>) => {
    const next: AboutMe = {
      cities: patch.cities ?? aboutMe.cities,
      needsSponsorship: patch.needsSponsorship ?? aboutMe.needsSponsorship,
      workAuthorizedIn: patch.workAuthorizedIn ?? aboutMe.workAuthorizedIn,
      languages: patch.languages ?? aboutMe.languages,
    };
    setAboutMe(next);
    setAboutCities(next.cities.join(', '));
    setAboutRights(next.workAuthorizedIn.join(', '));
    setAboutSponsor(next.needsSponsorship);
    setAboutLangs(next.languages.join(', '));
    if (optedIn) saveLocalAboutMe(next);
    if (plan) {
      computeAndTransition(description, next, trackedRecords, keptFlaggedIds, droppedFlaggedIds, shownType, false);
    }
  };

  const updateTrackedRecord = (move: DirectionMove, outcome: TrackOutcome, recordType: MoveRecord = 'personWord', feedback?: string) => {
    const nowIso = new Date().toISOString();
    setTrackedRecords(prev => {
      const idx = prev.findIndex(r => r.id === move.id);
      const nextEntry: TrackedMoveRecord = idx >= 0
        ? { ...prev[idx]!, outcome, ...(feedback !== undefined ? { feedback } : {}) }
        : {
          id: move.id,
          kind: move.kind,
          title: move.title,
          organisation: move.organisationName,
          url: move.linkUrl,
          approvedAt: nowIso,
          movedAt: nowIso,
          record: recordType,
          outcome,
          ...(feedback !== undefined ? { feedback } : {}),
        };
      const updated = idx >= 0 ? prev.map((r, i) => (i === idx ? nextEntry : r)) : [nextEntry, ...prev];
      if (optedIn) saveLocalRecords(updated);
      if (plan) {
        computeAndTransition(description, aboutMe, updated, keptFlaggedIds, droppedFlaggedIds, shownType, false);
      }
      return updated;
    });
  };

  const handleToggleOptIn = (enabled: boolean) => {
    setOptedIn(enabled);
    setLocalSaveOptIn(enabled, trackedRecords, aboutMe);
    setExportPreview(null);
  };

  const handleExportJson = () => {
    const json = serializeLocalExport(trackedRecords, aboutMe, optedIn);
    setExportPreview(json);
    try {
      const blob = new Blob([json], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = 'kanithanj-moves.json';
      a.click();
      URL.revokeObjectURL(url);
    } catch {
      // keep inline preview available even in restricted environments
    }
  };

  const handleDeleteLocal = () => {
    deleteLocalRecords();
    setOptedIn(false);
    setTrackedRecords([]);
    setAboutMe({ ...EMPTY_ABOUT_ME, cities: [], workAuthorizedIn: [], languages: [] });
    setAboutCities('');
    setAboutRights('');
    setAboutSponsor(false);
    setAboutLangs('');
    setExportPreview(null);
  };

  const topMove = displayList[0] ?? null;
  const activeMove = (plan ? [...plan.moves, ...plan.alternatives] : []).find(m => m.id === openId) ?? null;

  const flaggedList = plan?.flagged ?? [];
  const totalFlaggedPages = Math.max(1, Math.ceil(flaggedList.length / FLAGGED_PAGE_SIZE));
  const safeFlaggedPage = Math.min(flaggedPage, totalFlaggedPages - 1);
  const flaggedSlice = flaggedList.slice(safeFlaggedPage * FLAGGED_PAGE_SIZE, (safeFlaggedPage + 1) * FLAGGED_PAGE_SIZE);

  return (
    <section
      aria-labelledby={plan ? 'direction-heading' : 'q-work'}
      className="grid w-full min-w-0 gap-6"
      data-testid="reveal"
      data-column="main"
      data-step={directionState}
      data-direction-state={directionState}
    >
      {!plan && (
        <Stack gap={4}>
          <h2 id="q-work" className="text-xl font-semibold tracking-tight text-balance sm:text-3xl">
            What work have you been doing?
          </h2>
          <label className="grid gap-2 text-sm text-text-muted">
            A few lines is enough. This stays in this tab.
            <Textarea
              value={description}
              maxLength={MAX_CHARS + 200}
              rows={3}
              className="min-h-24"
              onChange={e => setDescription(e.target.value)}
              placeholder="e.g. Senior backend engineer, Go and Postgres, distributed systems"
              autoComplete="off"
              spellCheck
              data-testid="free-text"
            />
          </label>
          <details className="rounded-md border border-hairline bg-surface px-3 py-1">
            <summary className="flex min-h-11 cursor-pointer items-center text-sm text-text-muted focus-visible:outline-2 focus-visible:outline-accent">
              Paste a link or description (optional)
            </summary>
            <div className="pb-3 pt-1">
              <Input
                value={pastedTarget}
                onChange={e => setPastedTarget(e.target.value)}
                placeholder="https://example.com/jobs/backend-engineer"
                autoComplete="off"
                data-testid="pasted-target"
              />
            </div>
          </details>
          {pii.length > 0 && (
            <Alert tone="warn" role="alert" data-testid="pii-warning">
              This looks like personal details ({pii.join(', ')}). Matching does not need it.
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="ml-2"
                onClick={() => {
                  setDescription(d => redactPii(d));
                  setPastedTarget(t => redactPii(t));
                }}
              >
                Remove them
              </Button>
            </Alert>
          )}
          <div className="flex flex-wrap items-center gap-4">
            <Button type="button" data-testid="find-roles" onClick={handleFind} disabled={pii.length > 0}>
              Find roles
            </Button>
            <a
              className="inline-flex min-h-11 items-center text-sm text-text-muted underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
              href="#all"
            >
              Show all options
            </a>
          </div>
          {error && <Alert tone="trap" data-testid="out-of-scope">{error}</Alert>}
        </Stack>
      )}

      {plan && (
        <div className="reveal grid min-w-0 gap-6" data-testid="results">
          {/* Static top controls: stage line, direction sentence, Change button, next action (KD-05) */}
          <div className="grid min-w-0 gap-4 border-b border-hairline pb-5" data-testid="static-controls">
            <StageLine currentState={directionState} />

            <div className="grid min-w-0 gap-2">
              <p className="text-xs font-semibold text-text-muted">Where your work points</p>
              <h2
                id="direction-heading"
                className="text-xl font-semibold tracking-tight text-balance break-words sm:text-3xl"
                data-testid="direction-sentence"
              >
                {plan.directionSentence}
              </h2>
              <p className="text-sm text-text-muted break-words" data-testid="words-summary">
                {plan.wordsSummary}
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <Button
                type="button"
                variant="outline"
                data-testid="change-question"
                onClick={handleChangeQuestion}
              >
                Change
              </Button>
              <Button
                type="button"
                data-testid="next-action"
                disabled={!topMove && !activeMove}
                onClick={() => {
                  const target = activeMove ?? topMove;
                  if (!target) return;
                  if (openId !== target.id) openMove(target);
                  else if (directionState.startsWith('destinationOpen')) {
                    actor.send({ type: 'PREPARE' });
                    const r = registry.researchMove(target);
                    actor.send({ type: 'RESEARCHED', unchecked: r.unchecked });
                    actor.send({ type: 'DRAFTED' });
                  }
                }}
              >
                {openId ? 'Prepare active move' : 'Open first move'}
              </Button>
            </div>
          </div>

          {/* Six move type views + All (KD-23, KD-24) */}
          <div className="flex flex-wrap gap-2" role="group" aria-label="Move types" data-testid="move-type-tabs">
            <button
              type="button"
              aria-pressed={shownType === 'all'}
              data-testid="type-tab-all"
              onClick={() => handleSelectType('all')}
              className={`inline-flex min-h-11 items-center rounded-md border px-3 text-sm font-semibold focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent ${
                shownType === 'all' ? 'border-accent bg-accent text-text-on-accent' : 'border-border bg-surface text-text hover:bg-surface-alt'
              }`}
            >
              All
            </button>
            {DESTINATION_KINDS.map(kind => {
              const pressed = shownType === kind;
              return (
                <button
                  key={kind}
                  type="button"
                  aria-pressed={pressed}
                  data-testid={`type-tab-${kind}`}
                  onClick={() => handleSelectType(kind)}
                  className={`inline-flex min-h-11 items-center rounded-md border px-3 text-sm font-semibold focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent ${
                    pressed ? 'border-accent bg-accent text-text-on-accent' : 'border-border bg-surface text-text hover:bg-surface-alt'
                  }`}
                >
                  {KIND_META[kind].plural}
                </button>
              );
            })}
          </div>

          {/* Polite dwell status region */}
          <p className="min-h-5 text-xs text-text-muted" aria-live="polite" data-testid="dwell-status">
            {dwellText}
          </p>

          {/* Warnings live BELOW static controls (KD-05) */}
          {plan.poolStale && (
            <Alert tone="warn" data-testid="stale-data-warning">
              Data checked {formatShortDate(plan.checkedAt)}. Some items may have closed.
            </Alert>
          )}
          {plan.unavailableConnectors.length > 0 && (
            <Alert tone="warn" data-testid="unavailable-connectors">
              Skipped unavailable source: {plan.unavailableConnectors.map(c => `${c.label} (${c.reason})`).join(', ')}.
            </Alert>
          )}

          {isAlternatives && (
            <Alert tone="warn" data-testid="alternatives-notice">
              {shownType === 'all'
                ? 'No live job listings fit right now. Here are useful moves you can make from your own words.'
                : `No ${KIND_META[shownType].plural.toLowerCase()} are available right now. Here are useful moves of other types.`}
            </Alert>
          )}

          <div className="grid min-w-0 gap-3">
            <h3 className="text-base font-semibold text-text">
              {isAlternatives
                ? 'Alternative moves toward your direction'
                : shownType === 'all'
                  ? 'Next moves toward your direction'
                  : KIND_META[shownType].plural}
            </h3>
            <ul className="grid min-w-0 gap-3" data-testid="best-roles">
              {displayList.map(move => (
                <li key={move.id} className="min-w-0">
                  <MoveRow
                    move={move}
                    open={openId === move.id}
                    directionState={openId === move.id ? directionState : 'results'}
                    approvedCurrent={
                      snap.context.approvedVersion !== null &&
                      snap.context.approvedVersion === snap.context.version
                    }
                    description={description}
                    aboutMe={aboutMe}
                    userNote={notesByMove[move.id] ?? ''}
                    onChangeNote={val => setNotesByMove(prev => ({ ...prev, [move.id]: val }))}
                    registry={registry}
                    onToggle={() => openMove(move)}
                    onHover={m => setDwellText(dwellSummary(m.postedAt, m.checkedAt))}
                    onSaveAboutMe={handleSaveAboutMe}
                    onPrepare={() => {
                      actor.send({ type: 'PREPARE' });
                      const r = registry.researchMove(move);
                      actor.send({ type: 'RESEARCHED', unchecked: r.unchecked });
                      actor.send({ type: 'DRAFTED' });
                    }}
                    onReview={() => actor.send({ type: 'HE_REVIEWS' })}
                    onApprove={() => actor.send({ type: 'HE_APPROVES' })}
                    onEditPack={() => {
                      const cur = serializeDirectionState(actor.getSnapshot().value);
                      if (cur === 'approved' || cur === 'awaitingApproval') {
                        actor.send({ type: 'HE_CHANGES' });
                      } else if (cur === 'packPreview') {
                        actor.send({ type: 'HE_EDITS' });
                        actor.send({ type: 'DRAFTED' });
                      }
                    }}
                    onSkip={() => {
                      actor.send({ type: 'HE_SKIPS' });
                      actor.send({ type: 'BACK' });
                      setOpenId(null);
                    }}
                    onMoved={record => {
                      actor.send({ type: 'HE_MOVED', record });
                      updateTrackedRecord(move, 'moved', record);
                    }}
                    onConfirmation={seen => {
                      const cur = serializeDirectionState(actor.getSnapshot().value);
                      if (cur === 'needsCheck' && seen) {
                        actor.send({ type: 'HE_CONFIRMS' });
                        updateTrackedRecord(move, 'watching');
                      } else if (seen) {
                        actor.send({ type: 'CONFIRMATION_SEEN' });
                        updateTrackedRecord(move, 'watching');
                      } else {
                        actor.send({ type: 'NO_CONFIRMATION' });
                        updateTrackedRecord(move, 'needsCheck');
                      }
                    }}
                    onOutcome={outcome => {
                      if (outcome === 'nextStage') {
                        actor.send({ type: 'NEXT_STAGE_SEEN' });
                        updateTrackedRecord(move, 'nextStage');
                      } else if (outcome === 'waiting') {
                        actor.send({ type: 'NO_REPLY' });
                        updateTrackedRecord(move, 'waiting');
                      } else {
                        actor.send({ type: 'DECLINE_SEEN' });
                        updateTrackedRecord(move, 'declined');
                      }
                    }}
                    onRecordFeedback={fb => {
                      actor.send({ type: 'FEEDBACK_RECORDED' });
                      updateTrackedRecord(move, 'captured', 'personWord', fb);
                    }}
                  />
                </li>
              ))}
            </ul>

            {!isAlternatives && !more && visibleMoves.length > 3 && (
              <div>
                <Button type="button" variant="outline" data-testid="show-more" onClick={() => setMore(true)}>
                  Show more ({visibleMoves.length - 3} more)
                </Button>
              </div>
            )}
          </div>

          {/* Neutral flagged moves (KD-17, KD-18) — replaces Hidden roles list */}
          {flaggedList.length > 0 && (
            <section aria-label="Flagged moves" className="grid min-w-0 gap-3 rounded-lg border border-border bg-surface p-4" data-testid="flagged-section">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <p className="text-sm text-text-muted" data-testid="flagged-summary">
                  Flagged: {flaggedList.length} · each with a reason and the date checked
                </p>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  aria-expanded={flaggedOpen}
                  data-testid="flagged-toggle"
                  onClick={() => setFlaggedOpen(v => !v)}
                >
                  {flaggedOpen ? 'Hide' : 'Show'}
                </Button>
              </div>

              {flaggedOpen && (
                <div className="grid min-w-0 gap-3 border-t border-hairline pt-3">
                  <ul className="grid min-w-0 gap-3" data-testid="flagged-list">
                    {flaggedSlice.map(item => (
                      <li
                        key={item.id}
                        className="flex flex-wrap items-start justify-between gap-3 rounded-md border border-hairline bg-bg p-3 text-sm"
                        data-testid="flagged-item"
                        data-flagged-id={item.id}
                      >
                        <div className="min-w-0 flex-1 break-words">
                          <p className="font-semibold text-text">
                            {item.title}{item.organisation ? ` · ${item.organisation}` : ''}
                          </p>
                          <p className="mt-1 text-text-muted">
                            {item.reason} · {checkedDateText(item.checkedAt)}
                          </p>
                        </div>
                        <div className="flex shrink-0 flex-wrap gap-2">
                          <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            data-testid={`flagged-keep-${item.id}`}
                            onClick={() => handleKeepFlagged(item)}
                          >
                            Keep
                          </Button>
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            data-testid={`flagged-drop-${item.id}`}
                            onClick={() => handleDropFlagged(item)}
                          >
                            Drop
                          </Button>
                        </div>
                      </li>
                    ))}
                  </ul>
                  {totalFlaggedPages > 1 && (
                    <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-text-muted" data-testid="flagged-pagination">
                      <span>Page {safeFlaggedPage + 1} of {totalFlaggedPages}</span>
                      <div className="flex gap-2">
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          disabled={safeFlaggedPage === 0}
                          onClick={() => setFlaggedPage(p => Math.max(0, p - 1))}
                        >
                          Previous
                        </Button>
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          disabled={safeFlaggedPage >= totalFlaggedPages - 1}
                          onClick={() => setFlaggedPage(p => Math.min(totalFlaggedPages - 1, p + 1))}
                        >
                          Next
                        </Button>
                      </div>
                    </div>
                  )}
                </div>
              )}
            </section>
          )}

          {/* About me & Opt-in local tracking (KD-18, KD-19, KD-21) */}
          <div className="grid min-w-0 gap-3 border-t border-hairline pt-4">
            <details
              open={aboutOpen}
              onToggle={e => setAboutOpen((e.currentTarget as HTMLDetailsElement).open)}
              className="rounded-lg border border-border bg-surface px-4 py-1"
              data-testid="about-me-panel"
            >
              <summary className="flex min-h-11 cursor-pointer items-center justify-between text-sm font-semibold text-text focus-visible:outline-2 focus-visible:outline-accent">
                <span>About me (place, work rights, languages)</span>
              </summary>
              <div className="grid gap-3 pb-4 pt-2">
                <label className="grid gap-1 text-sm text-text-muted">
                  Cities you can work on-site
                  <Input
                    value={aboutCities}
                    onChange={e => setAboutCities(e.target.value)}
                    placeholder="e.g. Stockholm, Berlin"
                    autoComplete="off"
                    data-testid="cities"
                  />
                </label>
                <label className="flex min-h-11 items-center gap-2 text-sm text-text">
                  <input
                    type="checkbox"
                    className="size-4 accent-text"
                    checked={aboutSponsor}
                    onChange={e => setAboutSponsor(e.target.checked)}
                    data-testid="needs-sponsorship"
                  />
                  I need visa sponsorship
                </label>
                <label className="grid gap-1 text-sm text-text-muted">
                  Countries where you can work now
                  <Input
                    value={aboutRights}
                    onChange={e => setAboutRights(e.target.value)}
                    placeholder="e.g. SE, EU"
                    autoComplete="off"
                    data-testid="work-rights"
                  />
                </label>
                <label className="grid gap-1 text-sm text-text-muted">
                  Languages you work in
                  <Input
                    value={aboutLangs}
                    onChange={e => setAboutLangs(e.target.value)}
                    placeholder="e.g. English, Swedish"
                    autoComplete="off"
                    data-testid="languages-input"
                  />
                </label>
                <div>
                  <Button
                    type="button"
                    variant="outline"
                    data-testid="show-results-btn"
                    onClick={() => {
                      handleSaveAboutMe({
                        cities: parseCommaList(aboutCities),
                        needsSponsorship: aboutSponsor,
                        workAuthorizedIn: parseCommaList(aboutRights),
                        languages: parseCommaList(aboutLangs),
                      });
                      setAboutOpen(false);
                    }}
                  >
                    Show results
                  </Button>
                </div>
              </div>
            </details>

            <details className="rounded-lg border border-border bg-surface px-4 py-1" data-testid="local-tracking-panel">
              <summary className="flex min-h-11 cursor-pointer items-center justify-between text-sm font-semibold text-text focus-visible:outline-2 focus-visible:outline-accent">
                <span>Local tracking ({trackedRecords.length} recorded)</span>
              </summary>
              <div className="grid gap-3 pb-4 pt-2">
                <label className="flex min-h-11 items-center gap-2 text-sm text-text">
                  <input
                    type="checkbox"
                    className="size-4 accent-text"
                    checked={optedIn}
                    onChange={e => handleToggleOptIn(e.target.checked)}
                    data-testid="local-save-opt-in"
                  />
                  Save moves and About me in this browser (no account, no server)
                </label>
                <div className="flex flex-wrap gap-2">
                  <Button type="button" variant="outline" size="sm" data-testid="export-local-json" onClick={handleExportJson}>
                    Export JSON
                  </Button>
                  <Button type="button" variant="outline" size="sm" data-testid="delete-local-data" onClick={handleDeleteLocal}>
                    Delete local data
                  </Button>
                </div>
                {trackedRecords.length > 0 && (
                  <ul className="grid gap-2 text-sm" data-testid="tracked-list">
                    {trackedRecords.map(rec => (
                      <li key={rec.id} className="rounded-md border border-hairline bg-bg p-2">
                        <span className="font-semibold text-text">{rec.title}</span>
                        {rec.organisation ? ` · ${rec.organisation}` : ''}
                        {' · '}
                        <span className="text-text-muted">{rec.outcome}</span>
                      </li>
                    ))}
                  </ul>
                )}
                {exportPreview && (
                  <pre className="max-h-48 overflow-auto rounded-md border border-hairline bg-bg p-2 font-mono text-xs text-text" data-testid="export-json-preview">
                    {exportPreview}
                  </pre>
                )}
              </div>
            </details>
          </div>
        </div>
      )}
    </section>
  );
}

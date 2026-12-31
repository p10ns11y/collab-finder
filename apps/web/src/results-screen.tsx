import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { createActor } from 'xstate';
import { findPii, MAX_CHARS, MIN_CHARS, redactPii, STALE_DAYS, type PublicPool } from '../../../packages/core/src/index.ts';
import { createConnectorRegistry, runtimeConnectors } from './connectors.ts';
import { KIND_PLURAL } from './direction-catalog.ts';
import {
  buildDirection,
  dwellLabel,
  parsePastedMove,
  type ContextualPrompt,
  type DirectionMove,
} from './direction-data.ts';
import {
  DESTINATION_KINDS,
  directionMachine,
  stateKeyOf,
  type DestinationKind,
  type MoveRecord,
} from './direction-machine.ts';
import { MoveRowCard } from './direction-move-card.tsx';
import { AboutMeDialog, FlaggedSection, StageLine } from './direction-stage.tsx';
import { DirectionTracking } from './direction-tracking.tsx';
import { UncheckedLines } from './unchecked-lines.tsx';
import {
  deleteTrackedRecords,
  EMPTY_ABOUT_ME,
  enableTracking,
  isTrackingOptedIn,
  readSavedAboutMe,
  readTrackedMoves,
  saveAboutMeIfOptedIn,
  saveTrackedMove,
  type AboutMe,
  type TrackedMove,
  type TrackOutcome,
} from './tracking-store.ts';
import { Alert, Button, Input, Select, Stack, Textarea } from './ui/index.ts';

const TYPE_VIEWS: ReadonlyArray<{ value: DestinationKind | 'all'; label: string }> = [
  { value: 'all', label: 'All' },
  ...DESTINATION_KINDS.map(kind => ({ value: kind, label: KIND_PLURAL[kind] })),
];

const withViewTransition = (fn: () => void) => {
  const reduced = typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const doc = document as Document & { startViewTransition?: (cb: () => void) => unknown };
  if (!reduced && typeof doc.startViewTransition === 'function') doc.startViewTransition(fn);
  else fn();
};

const freshnessLine = (pool: PublicPool, shownMoves: ReadonlyArray<DirectionMove>): string => {
  const checked = pool.checkedRange.to.slice(0, 10);
  const posted = [...new Set(shownMoves.flatMap(move => (move.postedAt ? [move.postedAt.slice(0, 10)] : [])))].sort();
  const postedText = posted.length === 0
    ? 'Posted date unknown.'
    : posted.length === 1
      ? `Posted ${posted[0]}.`
      : `Posted ${posted[0]} to ${posted[posted.length - 1]}.`;
  const ageDays = Math.max(0, Math.floor((Date.now() - Date.parse(pool.checkedRange.to)) / 864e5));
  const staleText = ageDays > STALE_DAYS
    ? ` Older than ${STALE_DAYS} days (${ageDays} days ago); some roles may have closed since. Check the posting.`
    : '';
  return `Last checked ${checked}. ${postedText}${staleText}`;
};

const nextActionText = (stateKey: string, move: DirectionMove | null): string => {
  if (stateKey === 'alternatives') return 'Next action: pick a skill, project or study path below to keep moving.';
  if (stateKey === 'results') return 'Next action: open a move below to check fit, gaps and build a pack.';
  if (stateKey.startsWith('destinationOpen')) return 'Next action: prepare the pack inside the opened move.';
  if (stateKey === 'packPreview') return 'Next action: copy each field you need, then review and approve the pack.';
  if (stateKey === 'awaitingApproval') return 'Next action: confirm your approval in the dialog.';
  if (stateKey === 'approved') return `Next action: ${move ? move.handoffLabel : 'Open the destination form. You press Submit.'}`;
  if (stateKey === 'moved' || stateKey === 'needsCheck') return 'Next action: check whether you received confirmation.';
  return 'Next action: record outcomes as replies arrive.';
};

const splitCsv = (s: string): string[] => s.split(',').map(v => v.trim()).filter(Boolean);

export default function ResultsScreen({ pool }: { pool: PublicPool }) {
  const actorRef = useRef(createActor(directionMachine).start());
  const [snap, setSnap] = useState(() => actorRef.current.getSnapshot());
  const [description, setDescription] = useState('');
  const [pasteText, setPasteText] = useState('');
  const [pasteKind, setPasteKind] = useState<DestinationKind>('listing');
  const [pastedMoves, setPastedMoves] = useState<ReadonlyArray<DirectionMove>>([]);
  const [aboutMe, setAboutMe] = useState<AboutMe>(() => readSavedAboutMe() ?? EMPTY_ABOUT_ME);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [optedIn, setOptedIn] = useState<boolean>(() => isTrackingOptedIn());
  const [trackedMoves, setTrackedMoves] = useState<ReadonlyArray<TrackedMove>>(() => readTrackedMoves());
  const [keptIds, setKeptIds] = useState<ReadonlySet<string>>(() => new Set());
  const [droppedIds, setDroppedIds] = useState<ReadonlySet<string>>(() => new Set());
  const [error, setError] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const [openId, setOpenId] = useState<string | null>(null);
  const [dwellText, setDwellText] = useState('');
  const dwellTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const bindActor = useCallback((nextActor: ReturnType<typeof createActor<typeof directionMachine>>) => {
    actorRef.current.stop();
    actorRef.current = nextActor;
    nextActor.start();
    setSnap(nextActor.getSnapshot());
    return nextActor.subscribe(s => setSnap(s));
  }, []);

  useEffect(() => {
    const sub = actorRef.current.subscribe(s => setSnap(s));
    return () => {
      sub.unsubscribe();
      actorRef.current.stop();
      if (dwellTimer.current) clearTimeout(dwellTimer.current);
    };
  }, []);

  const stateKey = stateKeyOf(snap.value);
  const shown = snap.context.shown;
  const pii = useMemo(() => [...new Set(findPii(description).map(s => s.pii))], [description]);

  const built = useMemo(() => {
    if (description.trim().length < MIN_CHARS || pii.length > 0) return null;
    return buildDirection({
      description,
      pool,
      aboutMe,
      trackedMoves,
      keptIds,
      droppedIds,
      pastedMoves,
    });
  }, [description, pii.length, pool, aboutMe, trackedMoves, keptIds, droppedIds, pastedMoves]);

  const resetToResults = useCallback((
    moves: ReadonlyArray<DirectionMove>,
    flaggedMoves: ReadonlyArray<DirectionMove>,
    marketUsable: boolean,
    viewKind: DestinationKind | 'all' = 'all',
  ) => {
    const fresh = createActor(directionMachine);
    bindActor(fresh);
    fresh.send({ type: 'DESCRIBE', text: description });
    fresh.send({ type: 'POINTED', destinations: moves.length, marketUsable, moves: [...moves, ...flaggedMoves] });
    if (viewKind !== 'all') fresh.send({ type: 'SHOW_TYPE', kind: viewKind });
    setOpenId(null);
  }, [bindActor, description]);

  const run = (overrideAbout?: AboutMe) => {
    if (description.trim().length < MIN_CHARS) {
      setError(`At least ${MIN_CHARS} characters.`);
      return;
    }
    if (pii.length > 0) {
      setError('This looks like personal details. Matching does not need them.');
      return;
    }
    const nextBuilt = buildDirection({
      description,
      pool,
      aboutMe: overrideAbout ?? aboutMe,
      trackedMoves,
      keptIds,
      droppedIds,
      pastedMoves,
    });
    if (nextBuilt.error) {
      setError(nextBuilt.error);
      return;
    }
    setError(null);
    setMore(false);
    setOpenId(null);
    const a = actorRef.current;
    const allKnown = [...nextBuilt.activeMoves, ...nextBuilt.flaggedMoves];
    if (stateKeyOf(a.getSnapshot().value) === 'ask') {
      a.send({ type: 'DESCRIBE', text: description });
      a.send({ type: 'POINTED', destinations: nextBuilt.activeMoves.length, marketUsable: nextBuilt.marketUsable, moves: allKnown });
    } else {
      resetToResults(nextBuilt.activeMoves, nextBuilt.flaggedMoves, nextBuilt.marketUsable, shown);
    }
  };

  const handleAddPaste = () => {
    const added = parsePastedMove(pasteText, pasteKind, pool.checkedRange.to);
    if (!added) return;
    setPastedMoves(prev => [...prev.filter(m => m.id !== added.id), added]);
    setPasteText('');
  };

  const handleChange = () => {
    setOpenId(null);
    setDwellText('');
    const a = actorRef.current;
    const cur = stateKeyOf(a.getSnapshot().value);
    if (cur === 'results' || cur === 'alternatives') {
      a.send({ type: 'EDIT' });
    } else {
      const fresh = createActor(directionMachine);
      bindActor(fresh);
    }
  };

  const ensureListState = useCallback(() => {
    const a = actorRef.current;
    const cur = stateKeyOf(a.getSnapshot().value);
    if (cur === 'results' || cur === 'alternatives') return;
    if (cur.startsWith('destinationOpen') || cur === 'dropped') {
      a.send({ type: 'BACK' });
      return;
    }
    if (cur === 'packPreview') {
      a.send({ type: 'HE_REVIEWS' });
      a.send({ type: 'HE_SKIPS' });
      a.send({ type: 'BACK' });
      return;
    }
    if (cur === 'awaitingApproval') {
      a.send({ type: 'HE_SKIPS' });
      a.send({ type: 'BACK' });
      return;
    }
    if (built) resetToResults(built.activeMoves, built.flaggedMoves, built.marketUsable, shown);
  }, [built, resetToResults, shown]);

  const handleSelectType = (kind: DestinationKind | 'all') => {
    setOpenId(null);
    setMore(false);
    ensureListState();
    actorRef.current.send({ type: 'SHOW_TYPE', kind });
  };

  const handleToggleMove = useCallback((move: DirectionMove) => {
    withViewTransition(() => {
      if (openId === move.id) {
        ensureListState();
        setOpenId(null);
        return;
      }
      ensureListState();
      actorRef.current.send({ type: 'PICK', id: move.id, kind: move.kind });
      actorRef.current.send({ type: 'SCREEN_PASS' });
      setOpenId(move.id);
    });
  }, [ensureListState, openId]);

  const handleKeepFlagged = (move: DirectionMove) => {
    const nextKept = new Set([...keptIds, move.id]);
    setKeptIds(nextKept);
    withViewTransition(() => {
      ensureListState();
      actorRef.current.send({ type: 'PICK', id: move.id, kind: move.kind });
      actorRef.current.send({ type: 'SCREEN_FLAG', reason: move.flagReason ?? 'flagged' });
      actorRef.current.send({ type: 'HE_KEEPS' });
      setOpenId(move.id);
    });
  };

  const handleDropFlagged = (move: DirectionMove) => {
    setDroppedIds(prev => new Set([...prev, move.id]));
    ensureListState();
    actorRef.current.send({ type: 'PICK', id: move.id, kind: move.kind });
    actorRef.current.send({ type: 'SCREEN_FLAG', reason: move.flagReason ?? 'flagged' });
    actorRef.current.send({ type: 'HE_DROPS' });
  };

  const handleContextAnswer = (kind: ContextualPrompt['kind'], value: string) => {
    const values = splitCsv(value);
    const next: AboutMe = kind === 'place'
      ? { ...aboutMe, cities: [...new Set([...aboutMe.cities, ...values])] }
      : kind === 'workRights'
        ? { ...aboutMe, workAuthorizedIn: [...new Set([...aboutMe.workAuthorizedIn, ...values])], workRightsAnswered: true }
        : { ...aboutMe, languages: [...new Set([...aboutMe.languages, ...values])] };
    setAboutMe(next);
    saveAboutMeIfOptedIn(next);
  };

  const handleSaveAboutMe = (next: AboutMe) => {
    setAboutMe(next);
    saveAboutMeIfOptedIn(next);
    if (stateKey !== 'ask') {
      const nextBuilt = buildDirection({ description, pool, aboutMe: next, trackedMoves, keptIds, droppedIds, pastedMoves });
      if (!nextBuilt.error) resetToResults(nextBuilt.activeMoves, nextBuilt.flaggedMoves, nextBuilt.marketUsable, shown);
    }
  };

  const handlePrepare = (move: DirectionMove) => {
    const a = actorRef.current;
    a.send({ type: 'PREPARE' });
    const reg = createConnectorRegistry(runtimeConnectors());
    const research = reg.queryResearch(move);
    a.send({ type: 'RESEARCHED', unchecked: research.unchecked });
    a.send({ type: 'DRAFTED' });
  };

  const handleEditPack = () => {
    const a = actorRef.current;
    const cur = stateKeyOf(a.getSnapshot().value);
    if (cur === 'packPreview') {
      a.send({ type: 'HE_EDITS' });
      a.send({ type: 'DRAFTED' });
    } else if (cur === 'approved' || cur === 'awaitingApproval') {
      a.send({ type: 'HE_CHANGES' });
    }
  };

  const upsertTracked = (move: DirectionMove, outcome: TrackOutcome, record: MoveRecord, feedback?: string) => {
    const item: TrackedMove = {
      id: move.id,
      kind: move.kind,
      title: move.title,
      organisation: move.organisationName,
      url: move.actionUrl,
      outcome,
      recordedBy: record,
      updatedAt: new Date().toISOString(),
      ...(feedback ? { feedback } : {}),
    };
    setTrackedMoves(prev => [...prev.filter(r => r.id !== item.id), item]);
    if (optedIn) saveTrackedMove(item);
  };

  const handleDwell = (move: DirectionMove) => {
    if (dwellTimer.current) clearTimeout(dwellTimer.current);
    dwellTimer.current = setTimeout(() => {
      setDwellText(dwellLabel(move.postedAt, move.checkedAt));
    }, 150);
  };

  const handleLeave = () => {
    if (dwellTimer.current) clearTimeout(dwellTimer.current);
    setDwellText('');
  };

  const activeMoves = built?.activeMoves ?? [];
  const filteredMoves = shown === 'all' ? activeMoves : activeMoves.filter(m => m.kind === shown);
  const displayedMoves = stateKey === 'alternatives'
    ? (built?.alternatives.filter(m => shown === 'all' || m.kind !== shown) ?? [])
    : filteredMoves;
  const fallbackMoves = displayedMoves.length > 0 ? displayedMoves : (built?.alternatives ?? []);
  const initialCount = shown === 'all' ? 6 : 6;
  const visibleMoves = more ? fallbackMoves : fallbackMoves.slice(0, initialCount);
  const openedMove = visibleMoves.find(m => m.id === openId) ?? activeMoves.find(m => m.id === openId) ?? null;

  return (
    <section
      aria-labelledby={stateKey === 'ask' ? 'q-work' : 'direction-heading'}
      className="grid w-full min-w-0 gap-6"
      data-testid="reveal"
      data-column="main"
      data-step={stateKey}
    >
      <StageLine stateKey={stateKey} />

      {stateKey === 'ask' ? (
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
          <details className="rounded-md border border-border bg-surface px-3 py-2">
            <summary className="flex min-h-11 cursor-pointer items-center text-sm font-semibold text-text">
              Paste a link or add your own move (optional)
            </summary>
            <div className="mt-2 grid gap-3 pb-2">
              <label className="grid gap-1 text-xs text-text-muted">
                Move type
                <Select value={pasteKind} onChange={e => setPasteKind(e.target.value as DestinationKind)}>
                  {DESTINATION_KINDS.map(k => <option key={k} value={k}>{KIND_PLURAL[k]}</option>)}
                </Select>
              </label>
              <label className="grid gap-1 text-xs text-text-muted">
                Link or short description
                <Input
                  value={pasteText}
                  onChange={e => setPasteText(e.target.value)}
                  placeholder="https://... or open-source project name"
                  autoComplete="off"
                  data-testid="paste-move-input"
                />
              </label>
              <div>
                <Button type="button" variant="outline" size="sm" data-testid="add-pasted-move" onClick={handleAddPaste}>
                  Add to moves
                </Button>
              </div>
              {pastedMoves.length > 0 && (
                <p className="text-xs text-text-muted">Added {pastedMoves.length} move(s).</p>
              )}
            </div>
          </details>
          {pii.length > 0 && (
            <Alert tone="warn" role="alert" data-testid="pii-warning">
              This looks like personal details ({pii.join(', ')}). Matching does not need it.
              <Button type="button" variant="outline" size="sm" className="ml-2" onClick={() => setDescription(d => redactPii(d))}>
                Remove them
              </Button>
            </Alert>
          )}
          <div className="flex flex-wrap items-center gap-4">
            <Button type="button" data-testid="find-roles" onClick={() => run()} disabled={pii.length > 0}>
              Find directions
            </Button>
            <a className="inline-flex min-h-11 items-center text-sm text-text-muted underline focus-visible:outline-2 focus-visible:outline-accent" href="#all">
              Show all options
            </a>
          </div>
          {error && <Alert tone="trap" data-testid="out-of-scope">{error}</Alert>}
        </Stack>
      ) : built ? (
        <div className="grid min-w-0 gap-5" data-testid="results">
          <div className="grid min-w-0 gap-2 border-b border-hairline pb-4" data-testid="direction-header">
            <p className="text-xs text-text-muted">Where your work points</p>
            <h2
              id="direction-heading"
              data-testid="direction-sentence"
              className="reveal text-xl font-semibold tracking-tight text-balance sm:text-3xl"
            >
              {built.directionSentence}
            </h2>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-text-muted">
              <span className="break-words">{built.wordsLine}</span>
              <button
                type="button"
                data-testid="change-direction"
                onClick={handleChange}
                className="inline-flex min-h-11 cursor-pointer items-center text-sm font-semibold text-accent underline focus-visible:outline-2 focus-visible:outline-accent"
              >
                Change
              </button>
              <button
                type="button"
                data-testid="about-me-trigger"
                onClick={() => setAboutOpen(true)}
                className="inline-flex min-h-11 cursor-pointer items-center text-sm text-text-muted underline focus-visible:outline-2 focus-visible:outline-accent"
              >
                About me
              </button>
            </div>
            <p className="flex min-h-11 items-center text-sm font-semibold text-text" data-testid="next-action">
              {nextActionText(stateKey, openedMove)}
            </p>
          </div>

          <div role="group" aria-label="Move types" className="flex flex-wrap gap-2" data-testid="move-type-views">
            {TYPE_VIEWS.map(view => {
              const active = shown === view.value;
              return (
                <button
                  key={view.value}
                  type="button"
                  aria-pressed={active}
                  data-testid={`view-${view.value}`}
                  onClick={() => handleSelectType(view.value)}
                  className={
                    active
                      ? 'inline-flex min-h-11 cursor-pointer items-center rounded-pill border border-text bg-surface-alt px-3 text-sm font-semibold text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent'
                      : 'inline-flex min-h-11 cursor-pointer items-center rounded-pill border border-border bg-surface px-3 text-sm text-text hover:bg-surface-alt focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent'
                  }
                >
                  {view.label}
                </button>
              );
            })}
          </div>

          <p className="text-sm text-text-muted" data-testid="results-freshness">{freshnessLine(pool, visibleMoves)}</p>

          <p className="min-h-6 text-xs text-text-muted" aria-live="polite" data-testid="dwell-status">
            {dwellText}
          </p>

          {stateKey === 'alternatives' && (
            <Alert tone="info" data-testid="alternatives-panel">
              {shown === 'all'
                ? 'The current job source is empty or out of date. Here are concrete moves you can take now.'
                : `No ${KIND_PLURAL[shown].toLowerCase()} are available right now. Here are useful moves of other types.`}
            </Alert>
          )}

          {built.connectorFailures.map(f => (
            <Alert key={f.connectorId} tone="warn" data-testid="connector-warning">
              {f.connectorName} unavailable: {f.reason}.
            </Alert>
          ))}

          <div className="grid gap-3">
            <h3 className="text-base font-semibold text-text">
              {stateKey === 'alternatives'
                ? 'Alternative moves that keep you moving'
                : shown === 'all'
                  ? 'Directions that move you there'
                  : KIND_PLURAL[shown]}
            </h3>
            <ul className="grid gap-3" data-testid="best-roles">
              {visibleMoves.map(move => (
                <li key={move.id} className="min-w-0">
                  <MoveRowCard
                    move={move}
                    open={openId === move.id}
                    description={description}
                    aboutMe={aboutMe}
                    stateKey={stateKey}
                    approvedVersion={snap.context.approvedVersion}
                    version={snap.context.version}
                    unchecked={snap.context.unchecked}
                    onToggle={() => handleToggleMove(move)}
                    onDwell={handleDwell}
                    onLeave={handleLeave}
                    onContextAnswer={handleContextAnswer}
                    onPrepare={() => handlePrepare(move)}
                    onEditPack={handleEditPack}
                    onReviewPack={() => actorRef.current.send({ type: 'HE_REVIEWS' })}
                    onApprovePack={() => actorRef.current.send({ type: 'HE_APPROVES' })}
                    onCancelReview={() => actorRef.current.send({ type: 'HE_CHANGES' })}
                    onSkipPack={() => {
                      actorRef.current.send({ type: 'HE_SKIPS' });
                      actorRef.current.send({ type: 'BACK' });
                      setOpenId(null);
                    }}
                    onMoved={(record: MoveRecord) => {
                      actorRef.current.send({ type: 'HE_MOVED', record });
                      upsertTracked(move, 'moved', record);
                    }}
                    onConfirmationSeen={() => {
                      actorRef.current.send({ type: 'CONFIRMATION_SEEN' });
                      upsertTracked(move, 'watching', snap.context.record ?? 'personWord');
                    }}
                    onNoConfirmation={() => {
                      actorRef.current.send({ type: 'NO_CONFIRMATION' });
                      upsertTracked(move, 'needsCheck', snap.context.record ?? 'personWord');
                    }}
                    onConfirmWentThrough={() => {
                      actorRef.current.send({ type: 'HE_CONFIRMS' });
                      upsertTracked(move, 'watching', snap.context.record ?? 'personWord');
                    }}
                    onOutcome={outcome => {
                      const map = { declined: 'DECLINE_SEEN', nextStage: 'NEXT_STAGE_SEEN', waiting: 'NO_REPLY' } as const;
                      actorRef.current.send({ type: map[outcome] });
                      upsertTracked(move, outcome, snap.context.record ?? 'personWord');
                    }}
                    onFeedbackRecorded={feedback => {
                      actorRef.current.send({ type: 'FEEDBACK_RECORDED' });
                      upsertTracked(move, 'captured', snap.context.record ?? 'personWord', feedback);
                    }}
                  />
                </li>
              ))}
            </ul>
            {!more && fallbackMoves.length > initialCount && (
              <div>
                <Button type="button" variant="outline" data-testid="show-more" onClick={() => setMore(true)}>
                  Show more ({fallbackMoves.length - initialCount} more)
                </Button>
              </div>
            )}
          </div>

          <FlaggedSection flagged={built.flaggedMoves} onKeep={handleKeepFlagged} onDrop={handleDropFlagged} />

          {built.poolStaleWarning && (
            <div className="rounded-lg border border-hairline bg-surface px-4 py-3 text-sm text-text" data-testid="stale-warning">
              {built.poolStaleWarning}
            </div>
          )}

          <DirectionTracking
            optedIn={optedIn}
            records={trackedMoves}
            onOptIn={() => {
              enableTracking(trackedMoves, aboutMe);
              setOptedIn(true);
            }}
            onDelete={() => {
              deleteTrackedRecords();
              setTrackedMoves([]);
              setOptedIn(false);
            }}
          />

          <AboutMeDialog
            open={aboutOpen}
            aboutMe={aboutMe}
            onClose={() => setAboutOpen(false)}
            onSave={handleSaveAboutMe}
          />
          <UncheckedLines lines={snap.context.unchecked} />
        </div>
      ) : null}
    </section>
  );
}

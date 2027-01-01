import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { createActor } from 'xstate';
import { findPii, MAX_CHARS, MIN_CHARS, redactPii, STALE_DAYS, type MatchRow, type PublicPool } from '../../../packages/core/src/index.ts';
import { addConnector, EMPTY_REGISTRY, UNCHECKED_SALARY, type ConnectorRegistry } from './connector-registry.ts';
import { createConnectorRegistry, runtimeConnectors } from './connectors.ts';
import { KIND_PLURAL } from './direction-catalog.ts';
import {
  buildDirection,
  dwellLabel,
  parsePastedMove,
  type ContextualPrompt,
  type DirectionMove,
  type PackField,
} from './direction-data.ts';
import {
  createDirectionMachine,
  DESTINATION_KINDS,
  stateKeyOf,
  type DestinationKind,
  type DirectionContext,
  type MoveRecord,
} from './direction-machine.ts';
import { MoveRowCard } from './direction-move-card.tsx';
import { shownHint, type HintLocale } from './locale-hint.ts';
import { AboutMeDialog, FlaggedSection, StageLine } from './direction-stage.tsx';
import { DirectionTracking } from './direction-tracking.tsx';
import { approvedPackVerified, packText, readJourney, rememberWordsForReload, writeJourney, type SavedPack } from './journey-store.ts';
import type { ApplyPack, CvOutline, FindRolesChange } from './page-tools.ts';
import type { ConfirmOutcome, DirectionToolMove, HostAnswer, WebMcpHost } from './webmcp.ts';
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
  const byId = new Map(pool.rows.map(row => [row.id, row.posted_at]));
  const poolPosted = [...new Set(shownMoves.flatMap(move => {
    const p = byId.get(move.id);
    return p ? [p.slice(0, 10)] : [];
  }))].sort();
  const posted = poolPosted.length > 0
    ? poolPosted
    : [...new Set(shownMoves.flatMap(move => (move.postedAt ? [move.postedAt.slice(0, 10)] : [])))].sort();
  const postedText = posted.length === 0
    ? 'Posted date unknown.'
    : posted.length === 1
      ? `Posted ${posted[0]}.`
      : `Posted ${posted[0]} to ${posted[posted.length - 1]}.`;
  const ageDays = Math.max(0, Math.floor((Date.now() - Date.parse(pool.checkedRange.to)) / 864e5));
  const staleText = ageDays > STALE_DAYS
    ? ` Stale data. Older than ${STALE_DAYS} days (${ageDays} days ago); some roles may have closed since. Check the posting.`
    : '';
  return `Last checked ${checked}. ${postedText}${staleText}`;
};

const nextActionText = (stateKey: string, move: DirectionMove | null): string => {
  if (stateKey === 'alternatives') return 'Next action: pick a move below to keep going.';
  if (stateKey === 'results') return 'Next action: open a move below to check fit and gaps.';
  if (stateKey.startsWith('destinationOpen')) return 'Next action: prepare the pack inside the opened move.';
  if (stateKey === 'packPreview') return 'Next action: copy fields, then review and approve.';
  if (stateKey === 'awaitingApproval') return 'Next action: confirm your approval in the dialog.';
  if (stateKey === 'approved') return `Next action: ${move ? move.handoffLabel : 'Open the destination form. You press Submit.'}`;
  if (stateKey === 'moved' || stateKey === 'needsCheck') return 'Next action: check whether you received confirmation.';
  return 'Next action: record outcomes as replies arrive.';
};

const machineRegistry = (): ConnectorRegistry =>
  runtimeConnectors().reduce(
    (reg, c) => addConnector(reg, {
      id: c.id,
      kind: c.kind,
      transport: 'webmcp',
      capabilities: c.capabilities,
      destinationKinds: c.destinationKinds,
      asOf: c.asOf,
      reads: c.reads,
      writes: [],
    }),
    EMPTY_REGISTRY,
  );

const makeActor = () => createActor(createDirectionMachine(machineRegistry()));

const snapshotWithMoves = (
  snapshot: ReturnType<ReturnType<typeof makeActor>['getPersistedSnapshot']>,
  moves: ReadonlyArray<DirectionMove>,
) => {
  const current = snapshot as unknown as { context: DirectionContext };
  return {
    ...current,
    context: { ...current.context, moves },
  } as unknown as typeof snapshot;
};

const splitCsv = (s: string): string[] => s.split(',').map(v => v.trim()).filter(Boolean);

const scrollTopInstant = () => {
  if (typeof window !== 'undefined') window.scrollTo({ top: 0, left: 0, behavior: 'instant' });
};

const machineMoveList = (
  active: ReadonlyArray<DirectionMove>,
  alternatives: ReadonlyArray<DirectionMove>,
  flagged: ReadonlyArray<DirectionMove>,
  marketUsable: boolean,
): ReadonlyArray<DirectionMove> => {
  const base = marketUsable && active.length > 0 ? active : alternatives;
  const byId = new Map<string, DirectionMove>();
  for (const m of [...base, ...flagged]) byId.set(m.id, m);
  return [...byId.values()];
};

const pinHeldMoves = (
  previous: ReadonlyArray<DirectionMove>,
  inPlace: ReadonlyArray<DirectionMove>,
  held: ReadonlyMap<string, DirectionMove>,
  anchorId: string | null,
  openId: string | null,
): DirectionMove[] => {
  const pinId = anchorId ?? openId;
  if (!pinId || previous.length === 0) {
    const openMove = openId ? held.get(openId) : undefined;
    if (openMove && !inPlace.some(move => move.id === openMove.id)) return [...inPlace, openMove];
    return [...inPlace];
  }
  const index = previous.findIndex(move => move.id === pinId);
  if (index < 0) {
    const openMove = openId ? held.get(openId) : undefined;
    if (openMove && !inPlace.some(move => move.id === openMove.id)) return [...inPlace, openMove];
    return [...inPlace];
  }
  const prefix = previous.slice(0, index).map(move => held.get(move.id) ?? move);
  const prefixIds = new Set(prefix.map(move => move.id));
  const pinned = held.get(pinId) ?? previous[index]!;
  const rest = inPlace.filter(move => !prefixIds.has(move.id) && move.id !== pinId);
  const openMove = openId && openId !== pinId ? held.get(openId) : undefined;
  const withOpen = openMove && openMove.id !== pinned.id && !prefixIds.has(openMove.id) && !rest.some(move => move.id === openMove.id)
    ? [...rest, openMove]
    : rest;
  return [...prefix, pinned, ...withOpen];
};

const CONNECTOR_BACKED_KINDS: ReadonlySet<DestinationKind> = new Set(['project', 'collaboration', 'person']);

const alternativesLeadText = (shown: DestinationKind | 'all'): string => {
  if (shown === 'all') {
    return 'No matching roles are available from the current source. Here are real alternatives built from your own words and the job pool.';
  }
  const hasSource = !CONNECTOR_BACKED_KINDS.has(shown)
    || runtimeConnectors().some(c => c.destinationKinds.includes(shown));
  if (!hasSource) {
    return `No source connected yet for ${KIND_PLURAL[shown].toLowerCase()}. Here are real alternatives built from your own words and the job pool.`;
  }
  return `No ${KIND_PLURAL[shown].toLowerCase()} are available right now. Here are real alternatives built from your own words and the job pool.`;
};

const alternativesUncheckedLines = (
  shown: DestinationKind | 'all',
  lines: ReadonlyArray<string>,
): ReadonlyArray<string> => {
  if (!alternativesLeadText(shown).startsWith('No source connected yet for ')) return lines;
  return lines.filter(line => line === UNCHECKED_SALARY || !line.startsWith('Not checked: no source connected for '));
};

export default function ResultsScreen({ pool }: { pool: PublicPool }) {
  const savedJourney = useRef<ReturnType<typeof readJourney> | undefined>(undefined);
  if (savedJourney.current === undefined) savedJourney.current = readJourney();
  const actorRef = useRef(makeActor().start());
  const actorUnsub = useRef<(() => void) | null>(null);
  const [snap, setSnap] = useState(() => actorRef.current.getSnapshot());
  const [description, setDescription] = useState(() => savedJourney.current?.description ?? '');
  const [pasteText, setPasteText] = useState('');
  const [pasteKind, setPasteKind] = useState<DestinationKind>('listing');
  const [pastedMoves, setPastedMoves] = useState<ReadonlyArray<DirectionMove>>([]);
  const [aboutMe, setAboutMe] = useState<AboutMe>(() => savedJourney.current?.aboutMe ?? readSavedAboutMe() ?? EMPTY_ABOUT_ME);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [optedIn, setOptedIn] = useState<boolean>(() => isTrackingOptedIn());
  const [trackedMoves, setTrackedMoves] = useState<ReadonlyArray<TrackedMove>>(() => readTrackedMoves());
  const [keptIds, setKeptIds] = useState<ReadonlySet<string>>(() => new Set());
  const [droppedIds, setDroppedIds] = useState<ReadonlySet<string>>(() => new Set());
  const [error, setError] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const [openId, setOpenId] = useState<string | null>(null);
  const [dwellText, setDwellText] = useState('');
  const [rankNote, setRankNote] = useState('');
  const [showOutside, setShowOutside] = useState(false);
  const [hintCountry, setHintCountry] = useState<HintLocale | null>(() => savedJourney.current?.hintCountry ?? null);
  const dwellTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const focusRestore = useRef<string | null>(null);
  const rankAnchor = useRef<string | null>(null);
  const heldOrder = useRef<ReadonlyArray<DirectionMove>>([]);
  const packs = useRef<Record<string, SavedPack>>(savedJourney.current?.packs ?? {});
  const restoreOpen = useRef<string | null>(savedJourney.current?.openId ?? null);
  const restoredSearch = useRef(false);
  const closeFocus = useRef<string | null>(null);
  const toolVersion = useRef(0);
  const descriptionRef = useRef(description);
  const aboutMeRef = useRef(aboutMe);
  const trackedRef = useRef(trackedMoves);
  const keptRef = useRef(keptIds);
  const droppedRef = useRef(droppedIds);
  const pastedRef = useRef(pastedMoves);
  const builtRef = useRef<ReturnType<typeof buildDirection> | null>(null);
  const confirmWait = useRef<((outcome: ConfirmOutcome) => void) | null>(null);
  const [cvOutline, setCvOutline] = useState<CvOutline | null>(null);
  const [applyPack, setApplyPack] = useState<ApplyPack | null>(null);
  const [confirmAsk, setConfirmAsk] = useState<{ title: string; body: string; pack: ApplyPack } | null>(null);
  descriptionRef.current = description;
  aboutMeRef.current = aboutMe;
  trackedRef.current = trackedMoves;
  keptRef.current = keptIds;
  droppedRef.current = droppedIds;
  pastedRef.current = pastedMoves;

  const bindActor = useCallback((nextActor: ReturnType<typeof makeActor>) => {
    actorUnsub.current?.();
    actorRef.current.stop();
    actorRef.current = nextActor;
    nextActor.start();
    setSnap(nextActor.getSnapshot());
    const sub = nextActor.subscribe(s => setSnap(s));
    actorUnsub.current = () => sub.unsubscribe();
  }, []);

  useEffect(() => {
    const sub = actorRef.current.subscribe(s => setSnap(s));
    actorUnsub.current = () => sub.unsubscribe();
    return () => {
      actorUnsub.current?.();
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
    alternatives: ReadonlyArray<DirectionMove>,
    flaggedMoves: ReadonlyArray<DirectionMove>,
    marketUsable: boolean,
    viewKind: DestinationKind | 'all' = 'all',
  ) => {
    const fresh = makeActor();
    bindActor(fresh);
    fresh.send({ type: 'DESCRIBE', text: description });
    fresh.send({
      type: 'POINTED',
      destinations: moves.length,
      marketUsable,
      moves: machineMoveList(moves, alternatives, flaggedMoves, marketUsable),
    });
    if (viewKind !== 'all') fresh.send({ type: 'SHOW_TYPE', kind: viewKind });
    setOpenId(null);
  }, [bindActor, description]);

  const rerankInPlace = useCallback((
    moves: ReadonlyArray<DirectionMove>,
    alternatives: ReadonlyArray<DirectionMove>,
    flaggedMoves: ReadonlyArray<DirectionMove>,
    marketUsable: boolean,
    viewKind: DestinationKind | 'all' = 'all',
  ) => {
    const a = actorRef.current;
    const cur = stateKeyOf(a.getSnapshot().value);
    if (cur === 'ask' || cur === 'pointing') {
      resetToResults(moves, alternatives, flaggedMoves, marketUsable, viewKind);
      return;
    }
    const restored = createActor(createDirectionMachine(machineRegistry()), {
      snapshot: snapshotWithMoves(
        a.getPersistedSnapshot(),
        machineMoveList(moves, alternatives, flaggedMoves, marketUsable),
      ),
    });
    bindActor(restored);
    if (viewKind !== 'all' && restored.getSnapshot().context.shown !== viewKind) {
      restored.send({ type: 'SHOW_TYPE', kind: viewKind });
    }
  }, [bindActor, resetToResults]);

  const listingMovesOf = (nextBuilt: ReturnType<typeof buildDirection>): DirectionToolMove[] =>
    [...nextBuilt.activeMoves, ...nextBuilt.alternatives, ...nextBuilt.flaggedMoves]
      .filter(move => move.kind === 'listing')
      .map(move => ({ id: move.id, title: move.title, company: move.organisationName ?? ('organisation' in move ? move.organisation ?? '' : ''), kind: move.kind }));

  const run = (overrideAbout?: AboutMe, overrideDescription?: string) => {
    const text = overrideDescription ?? description;
    if (text.trim().length < MIN_CHARS) {
      setError(`At least ${MIN_CHARS} characters.`);
      return null;
    }
    if (findPii(text).length > 0) {
      setError('This looks like personal details. Matching does not need them.');
      return null;
    }
    const nextBuilt = buildDirection({
      description: text,
      pool,
      aboutMe: overrideAbout ?? aboutMe,
      trackedMoves,
      keptIds,
      droppedIds,
      pastedMoves,
    });
    if (nextBuilt.error) {
      setError(nextBuilt.error);
      return null;
    }
    setError(null);
    setMore(false);
    setOpenId(null);
    setShowOutside(false);
    rankAnchor.current = null;
    heldOrder.current = [];
    const a = actorRef.current;
    const allKnown = machineMoveList(nextBuilt.activeMoves, nextBuilt.alternatives, nextBuilt.flaggedMoves, nextBuilt.marketUsable);
    if (stateKeyOf(a.getSnapshot().value) === 'ask') {
      a.send({ type: 'DESCRIBE', text });
      a.send({ type: 'POINTED', destinations: nextBuilt.activeMoves.length, marketUsable: nextBuilt.marketUsable, moves: allKnown });
    } else {
      resetToResults(nextBuilt.activeMoves, nextBuilt.alternatives, nextBuilt.flaggedMoves, nextBuilt.marketUsable, shown);
    }
    builtRef.current = nextBuilt;
    scrollTopInstant();
    return nextBuilt;
  };

  const handleAddPaste = () => {
    const added = parsePastedMove(pasteText, pasteKind, pool.checkedRange.to);
    if (!added) return;
    setPastedMoves(prev => [...prev.filter(m => m.id !== added.id), added]);
    setPasteText('');
  };

  const handleChange = () => {
    setOpenId(null);
    setShowOutside(false);
    rankAnchor.current = null;
    heldOrder.current = [];
    setDwellText('');
    const a = actorRef.current;
    const cur = stateKeyOf(a.getSnapshot().value);
    if (cur === 'results' || cur === 'alternatives') {
      a.send({ type: 'EDIT' });
    } else {
      const fresh = makeActor();
      bindActor(fresh);
    }
    scrollTopInstant();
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
    if (built) resetToResults(built.activeMoves, built.alternatives, built.flaggedMoves, built.marketUsable, shown);
  }, [built, resetToResults, shown]);

  const handleSelectType = (kind: DestinationKind | 'all') => {
    setOpenId(null);
    rankAnchor.current = null;
    setMore(false);
    ensureListState();
    actorRef.current.send({ type: 'SHOW_TYPE', kind });
  };

  const readPackFields = (moveId: string): PackField[] => {
    const root = document.querySelector(`[data-move-id="${moveId}"]`);
    if (!root) return [];
    return [...root.querySelectorAll('[data-testid^="pack-field-"]')].flatMap(node => {
      const id = node.getAttribute('data-testid')?.slice('pack-field-'.length) ?? '';
      const label = node.querySelector('label')?.textContent?.trim() ?? '';
      const area = node.querySelector('textarea');
      if (!id || !(area instanceof HTMLTextAreaElement)) return [];
      return [{ id, label, text: area.value }];
    });
  };

  const rememberPack = (move: DirectionMove) => {
    const current = actorRef.current.getSnapshot();
    const key = stateKeyOf(current.value);
    if (current.context.id !== move.id) return;
    const approved = key === 'approved' && current.context.approvedVersion === current.context.version;
    if (!approved) {
      if (!packs.current[move.id]) return;
      const next = { ...packs.current };
      delete next[move.id];
      packs.current = next;
      return;
    }
    const fields = readPackFields(move.id);
    if (fields.length === 0) return;
    packs.current = {
      ...packs.current,
      [move.id]: {
        kind: move.kind,
        approved: true,
        unchecked: current.context.unchecked,
        record: current.context.record,
        fields,
        approvedText: packText(fields),
      },
    };
  };

  const restorePack = (move: DirectionMove) => {
    const saved = packs.current[move.id];
    const a = actorRef.current;
    a.send({ type: 'PICK', id: move.id, kind: move.kind });
    a.send({ type: 'SCREEN_PASS' });
    if (!saved || !approvedPackVerified(saved)) {
      if (saved) {
        const next = { ...packs.current };
        delete next[move.id];
        packs.current = next;
      }
      return;
    }
    a.send({ type: 'PREPARE' });
    a.send({ type: 'RESEARCHED', unchecked: [...saved.unchecked] });
    a.send({ type: 'DRAFTED' });
    a.send({ type: 'HE_REVIEWS' });
    a.send({ type: 'HE_APPROVES' });
  };

  const handleToggleMove = useCallback((move: DirectionMove) => {
    withViewTransition(() => {
      if (openId === move.id) {
        rememberPack(move);
        const card = document.querySelector(`[data-move-id="${move.id}"]`);
        if (card?.getAttribute('data-outside-place') === 'true') closeFocus.current = move.id;
        ensureListState();
        setOpenId(null);
        rankAnchor.current = null;
        return;
      }
      if (openId) {
        const previous = document.querySelector(`[data-move-id="${openId}"]`);
        if (previous) rememberPack({ id: openId, kind: (previous.getAttribute('data-move-kind') ?? move.kind) as DirectionMove['kind'] } as DirectionMove);
      }
      ensureListState();
      restorePack(move);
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

  const chooseHintCountry = (locale: HintLocale) => {
    if (hintCountry === locale) return;
    setHintCountry(locale);
    const move = openId ? moveById.get(openId) : undefined;
    const hint = move ? shownHint(locale, move.kind)?.text : undefined;
    const name = locale === 'SE' ? 'Sweden' : 'United States';
    const note = hint ? `${name}. ${hint}` : name;
    setRankNote('');
    window.setTimeout(() => setRankNote(note), 0);
  };

  const announceRank = (nextBuilt: NonNullable<typeof built>) => {
    const label = nextBuilt.placeLabel;
    const note = label ? `Moves updated for ${label}.` : 'Moves updated.';
    setRankNote('');
    window.setTimeout(() => setRankNote(note), 0);
  };

  const handleContextAnswer = (kind: ContextualPrompt['kind'], value: string) => {
    const values = splitCsv(value);
    const next: AboutMe = kind === 'place'
      ? { ...aboutMe, cities: [...new Set([...aboutMe.cities, ...values])] }
      : kind === 'workRights'
        ? { ...aboutMe, workAuthorizedIn: [...new Set([...aboutMe.workAuthorizedIn, ...values])], workRightsAnswered: true }
        : { ...aboutMe, languages: [...new Set([...aboutMe.languages, ...values])] };
    focusRestore.current = `context-save-${kind}`;
    rankAnchor.current = openId;
    setAboutMe(next);
    saveAboutMeIfOptedIn(next);
    if (stateKey !== 'ask' && (kind === 'place' || kind === 'workRights')) {
      const nextBuilt = buildDirection({ description, pool, aboutMe: next, trackedMoves, keptIds, droppedIds, pastedMoves });
      if (!nextBuilt.error) {
        rerankInPlace(nextBuilt.activeMoves, nextBuilt.alternatives, nextBuilt.flaggedMoves, nextBuilt.marketUsable, shown);
        announceRank(nextBuilt);
      }
    }
  };

  const handleSaveAboutMe = (next: AboutMe) => {
    focusRestore.current = 'about-me-trigger';
    rankAnchor.current = openId;
    const placeOrRightsChanged = next.cities.join('|') !== aboutMe.cities.join('|')
      || next.workAuthorizedIn.join('|') !== aboutMe.workAuthorizedIn.join('|')
      || next.workRightsAnswered !== aboutMe.workRightsAnswered;
    setAboutMe(next);
    saveAboutMeIfOptedIn(next);
    if (stateKey !== 'ask') {
      const nextBuilt = buildDirection({ description, pool, aboutMe: next, trackedMoves, keptIds, droppedIds, pastedMoves });
      if (!nextBuilt.error) {
        rerankInPlace(nextBuilt.activeMoves, nextBuilt.alternatives, nextBuilt.flaggedMoves, nextBuilt.marketUsable, shown);
        if (placeOrRightsChanged) announceRank(nextBuilt);
      }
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

  const moveById = useMemo(() => {
    const map = new Map<string, DirectionMove>();
    if (!built) return map;
    for (const m of [...built.activeMoves, ...built.alternatives, ...built.flaggedMoves]) {
      map.set(m.id, m);
    }
    return map;
  }, [built]);

  const flaggedIdSet = useMemo(() => new Set((built?.flaggedMoves ?? []).map(m => m.id)), [built]);

  const machineMoves = useMemo(
    () => snap.context.moves
      .filter(m => !flaggedIdSet.has(m.id))
      .map(m => moveById.get(m.id))
      .filter((m): m is DirectionMove => m !== undefined),
    [snap.context.moves, flaggedIdSet, moveById],
  );

  const filteredMoves = shown === 'all' ? machineMoves : machineMoves.filter(m => m.kind === shown);
  const altFromMachine = machineMoves.filter(m => (shown === 'all' ? m.kind !== 'listing' : m.kind !== shown));
  const displayedMoves = stateKey === 'alternatives'
    ? (altFromMachine.length > 0 ? altFromMachine : (built?.alternatives ?? []))
    : filteredMoves;
  const outsideIdSet = useMemo(() => new Set(built?.outsidePlaceIds ?? []), [built]);
  const heldById = new Map(moveById);
  for (const move of heldOrder.current) {
    if (!heldById.has(move.id)) heldById.set(move.id, move);
  }
  const inPlaceMoves = displayedMoves.filter(move => !outsideIdSet.has(move.id));
  const anchoredMoves = pinHeldMoves(heldOrder.current, inPlaceMoves, heldById, rankAnchor.current, openId);
  const fallbackMoves = anchoredMoves.length > 0 ? anchoredMoves : (built?.alternatives ?? []);
  const initialCount = 6;
  const slicedMoves = more ? fallbackMoves : fallbackMoves.slice(0, initialCount);
  const openedHidden = openId ? fallbackMoves.find(move => move.id === openId) : undefined;
  const visibleMoves = openId && openedHidden && !slicedMoves.some(move => move.id === openId)
    ? [...slicedMoves, openedHidden]
    : slicedMoves;
  const shownMainIds = useMemo(() => new Set(visibleMoves.map(move => move.id)), [visibleMoves]);
  const hiddenOutside = displayedMoves.filter(move => outsideIdSet.has(move.id) && !shownMainIds.has(move.id));
  const outsideShown = showOutside ? hiddenOutside : [];
  const openedMove = visibleMoves.find(m => m.id === openId) ?? machineMoves.find(m => m.id === openId) ?? (openId ? moveById.get(openId) ?? null : null);
  const outsideCount = hiddenOutside.length;
  const moveIsOutside = (move: DirectionMove) =>
    outsideIdSet.has(move.id) || move.flagCode === 'onsite-excluded-city';

  useEffect(() => {
    const testId = focusRestore.current;
    if (!testId) return;
    const node = document.querySelector(`[data-testid="${testId}"]`);
    if (node instanceof HTMLElement) node.focus({ preventScroll: true });
    else {
      const openToggle = document.querySelector('[data-testid="role-open"][aria-expanded="true"]');
      if (openToggle instanceof HTMLElement) openToggle.focus({ preventScroll: true });
      else {
        const trigger = document.querySelector('[data-testid="about-me-trigger"]');
        if (trigger instanceof HTMLElement) trigger.focus({ preventScroll: true });
      }
    }
    focusRestore.current = null;
  }, [aboutMe, openId, built]);

  useEffect(() => {
    heldOrder.current = visibleMoves;
  }, [visibleMoves]);

  useEffect(() => {
    writeJourney({ description: '', aboutMe, openId, packs: packs.current, hintCountry });
  }, [aboutMe, openId, snap, hintCountry]);

  useEffect(() => {
    const save = () => {
      const field = document.querySelector('[data-testid="free-text"]');
      const words = field instanceof HTMLTextAreaElement && field.value ? field.value : description;
      if (openId) {
        const openMove = document.querySelector(`[data-move-id="${openId}"]`);
        const kind = openMove?.getAttribute('data-move-kind');
        if (kind) rememberPack({ id: openId, kind } as DirectionMove);
      }
      rememberWordsForReload(words);
      writeJourney({ description: words, aboutMe, openId, packs: packs.current, hintCountry });
    };
    window.addEventListener('pagehide', save);
    return () => window.removeEventListener('pagehide', save);
  }, [description, aboutMe, openId, hintCountry]);

  useEffect(() => {
    if (restoredSearch.current || !savedJourney.current?.description) return;
    restoredSearch.current = true;
    run();
  }, []);

  useEffect(() => {
    const id = restoreOpen.current;
    if (!id || !built || stateKey === 'ask' || stateKey === 'pointing') return;
    const move = moveById.get(id);
    if (!move) return;
    restoreOpen.current = null;
    ensureListState();
    restorePack(move);
    setOpenId(id);
  }, [built, stateKey, moveById, ensureListState]);

  useEffect(() => {
    builtRef.current = built;
  }, [built]);

  useEffect(() => {
    const registration = new AbortController();
    const settleConfirm = (outcome: ConfirmOutcome) => {
      const wait = confirmWait.current;
      confirmWait.current = null;
      setConfirmAsk(null);
      wait?.(outcome);
    };
    const rowOf = (id: string): MatchRow | null => {
      const current = builtRef.current;
      if (!current) return null;
      for (const move of [...current.activeMoves, ...current.alternatives, ...current.flaggedMoves]) {
        if (move.id === id && move.matchRow) return move.matchRow;
      }
      return null;
    };
    const host: WebMcpHost = {
      version: () => toolVersion.current,
      description: () => descriptionRef.current,
      pending: () => confirmWait.current !== null,
      rowOf,
      search: (change: FindRolesChange): HostAnswer => {
        const text = change.description ?? descriptionRef.current;
        if (text.trim().length < MIN_CHARS) {
          return { stateVersion: toolVersion.current, moves: [], error: `At least ${MIN_CHARS} characters.` };
        }
        if (findPii(text).length > 0) {
          return { stateVersion: toolVersion.current, moves: [], error: 'This looks like personal details. Matching does not need them.' };
        }
        const nextBuilt = buildDirection({
          description: text,
          pool,
          aboutMe: aboutMeRef.current,
          trackedMoves: trackedRef.current,
          keptIds: keptRef.current,
          droppedIds: droppedRef.current,
          pastedMoves: pastedRef.current,
        });
        if (nextBuilt.error) return { stateVersion: toolVersion.current, moves: [], error: nextBuilt.error };
        setDescription(text);
        descriptionRef.current = text;
        setError(null);
        setMore(false);
        setOpenId(null);
        setShowOutside(false);
        setCvOutline(null);
        setApplyPack(null);
        rankAnchor.current = null;
        heldOrder.current = [];
        const a = actorRef.current;
        const allKnown = machineMoveList(nextBuilt.activeMoves, nextBuilt.alternatives, nextBuilt.flaggedMoves, nextBuilt.marketUsable);
        if (stateKeyOf(a.getSnapshot().value) === 'ask') {
          a.send({ type: 'DESCRIBE', text });
          a.send({ type: 'POINTED', destinations: nextBuilt.activeMoves.length, marketUsable: nextBuilt.marketUsable, moves: allKnown });
        } else {
          resetToResults(nextBuilt.activeMoves, nextBuilt.alternatives, nextBuilt.flaggedMoves, nextBuilt.marketUsable, shown);
        }
        builtRef.current = nextBuilt;
        toolVersion.current += 1;
        scrollTopInstant();
        return { stateVersion: toolVersion.current, moves: listingMovesOf(nextBuilt), error: null };
      },
      confirmApplyOrSend: ask => new Promise(resolve => {
        confirmWait.current?.('cancelled');
        confirmWait.current = resolve;
        setConfirmAsk(ask);
      }),
      showCvOutline: outline => {
        setCvOutline(outline);
        setApplyPack(null);
        return Promise.resolve(true);
      },
      showApplyPack: pack => {
        setApplyPack(pack);
        setCvOutline(null);
        return Promise.resolve(true);
      },
    };
    void import('./webmcp.ts').then(m => m.registerWebMcp(host, registration.signal)).catch(() => undefined);
    return () => {
      registration.abort();
      settleConfirm('cancelled');
    };
  }, [pool, resetToResults, shown]);

  useEffect(() => {
    if (closeFocus.current === null || openId) return;
    const nextId = closeFocus.current;
    closeFocus.current = null;
    const toggle = document.querySelector('[data-testid="outside-place-toggle"]');
    if (toggle instanceof HTMLElement) {
      toggle.focus({ preventScroll: true });
      return;
    }
    const closed = nextId ? document.querySelector(`[data-move-id="${nextId}"]`) : null;
    const articles = [...document.querySelectorAll('[data-testid="best-roles"] article, [data-testid="outside-place-list"] article')];
    const at = closed ? articles.indexOf(closed) : -1;
    const neighbor = articles[at + 1] ?? articles[at - 1] ?? articles[0];
    const next = neighbor?.querySelector('[data-testid="role-open"]') ?? null;
    if (next instanceof HTMLElement) {
      next.focus({ preventScroll: true });
      return;
    }
    const any = document.querySelector('[data-testid="role-open"]');
    if (any instanceof HTMLElement) any.focus({ preventScroll: true });
  }, [openId, built, showOutside]);

  return (
    <section
      aria-labelledby={stateKey === 'ask' ? 'q-work' : 'direction-heading'}
      className="grid w-full min-w-0 gap-4"
      data-testid="reveal"
      data-column="main"
      data-step={stateKey}
    >
      <StageLine stateKey={stateKey} />

      {cvOutline && (
        <div className="grid gap-2 rounded-lg border border-hairline bg-surface px-4 py-3 text-sm text-text" data-testid="cv-outline">
          <p className="font-semibold">{cvOutline.title} at {cvOutline.company}</p>
          <p>{cvOutline.lead}</p>
          <ul className="grid gap-1">
            {cvOutline.emphasize.map(line => <li key={line}>{line}</li>)}
          </ul>
          <p className="text-text-muted">{cvOutline.notice}</p>
        </div>
      )}
      {applyPack && (
        <div className="grid gap-2 rounded-lg border border-hairline bg-surface px-4 py-3 text-sm text-text" data-testid="apply-pack">
          <p className="font-semibold">{applyPack.title} at {applyPack.company}</p>
          <p>{applyPack.location ?? 'Location not stated'} · {applyPack.remote}</p>
          <a className="underline" href={applyPack.url} rel="noopener noreferrer" target="_blank">{applyPack.url}</a>
          <ul className="grid gap-1">
            {applyPack.checklist.map(item => <li key={item}>{item}</li>)}
          </ul>
          <p className="text-text-muted">{applyPack.notice}</p>
        </div>
      )}
      {confirmAsk && (
        <div className="grid gap-2 rounded-lg border border-hairline bg-surface px-4 py-3 text-sm text-text" data-testid="person-confirm" role="dialog" aria-labelledby="person-confirm-title">
          <p id="person-confirm-title" className="font-semibold">{confirmAsk.title}</p>
          <p>{confirmAsk.body}</p>
          <p className="text-text-muted">{confirmAsk.pack.notice}</p>
          <div className="flex flex-wrap gap-3">
            <Button type="button" onClick={() => { confirmWait.current?.('confirmed'); confirmWait.current = null; setConfirmAsk(null); }}>Confirm</Button>
            <Button type="button" variant="outline" onClick={() => { confirmWait.current?.('cancelled'); confirmWait.current = null; setConfirmAsk(null); }}>Cancel</Button>
          </div>
        </div>
      )}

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
          </div>
          {error && <Alert tone="trap" data-testid="out-of-scope">{error}</Alert>}
        </Stack>
      ) : built ? (
        <div className="grid min-w-0 gap-4" data-testid="results">
          <div className="grid min-w-0 gap-1.5 border-b border-hairline pb-3" data-testid="direction-header">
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

          <div role="group" aria-label="Move types" className="chip-rail w-full min-w-0" data-testid="move-type-views">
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

          <p className="min-h-4 text-xs text-text-muted max-[18rem]:min-h-8" data-testid="dwell-status">
            {dwellText}
          </p>
          <output className="sr-only" role="status" aria-live="polite" data-testid="rank-status">
            {rankNote}
          </output>

          {stateKey === 'alternatives' && (
            <Alert tone="info" data-testid="alternatives-panel" className="grid gap-2">
              <p>{alternativesLeadText(shown)}</p>
              <UncheckedLines lines={alternativesUncheckedLines(shown, snap.context.unchecked)} className="grid gap-1 text-sm text-current" />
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
            <ul className="rank-shift grid gap-3" data-testid="best-roles">
              {visibleMoves.map(move => (
                <li key={move.id} className="min-w-0">
                  <MoveRowCard
                    move={move}
                    open={openId === move.id}
                    description={description}
                    aboutMe={aboutMe}
                    moves={built.activeMoves}
                    outside={moveIsOutside(move)}
                    placeLabel={built.placeLabel}
                    hintCountry={hintCountry}
                    stateKey={stateKey}
                    approvedVersion={snap.context.approvedVersion}
                    version={snap.context.version}
                    unchecked={snap.context.unchecked}
                    restoredFields={approvedPackVerified(packs.current[move.id]) ? packs.current[move.id]?.fields : undefined}
                    onToggle={() => handleToggleMove(move)}
                    onDwell={handleDwell}
                    onLeave={handleLeave}
                    onContextAnswer={handleContextAnswer}
                    onHintCountry={chooseHintCountry}
                    onPrepare={() => handlePrepare(move)}
                    onEditPack={handleEditPack}
                    onReviewPack={() => actorRef.current.send({ type: 'HE_REVIEWS' })}
                    onApprovePack={() => {
                      actorRef.current.send({ type: 'HE_APPROVES' });
                      rememberPack(move);
                    }}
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
            {outsideCount > 0 && built.placeLabel && (
              <button
                type="button"
                data-testid="outside-place-toggle"
                aria-expanded={showOutside}
                aria-controls="outside-place-list"
                onClick={() => setShowOutside(value => !value)}
                className="umber-rule inline-flex min-h-11 w-full cursor-pointer items-center px-3 text-left text-sm text-text underline focus-visible:outline-2 focus-visible:outline-accent"
              >
                {outsideCount} more outside {built.placeLabel}
              </button>
            )}
            {outsideShown.length > 0 && (
              <ul id="outside-place-list" className="grid gap-3" data-testid="outside-place-list">
                {outsideShown.map(move => (
                  <li key={move.id} className="min-w-0">
                    <MoveRowCard
                      move={move}
                      open={openId === move.id}
                      description={description}
                      aboutMe={aboutMe}
                      moves={built.activeMoves}
                      outside
                      placeLabel={built.placeLabel}
                      hintCountry={hintCountry}
                      stateKey={stateKey}
                      approvedVersion={snap.context.approvedVersion}
                      version={snap.context.version}
                      unchecked={snap.context.unchecked}
                      restoredFields={approvedPackVerified(packs.current[move.id]) ? packs.current[move.id]?.fields : undefined}
                      onToggle={() => handleToggleMove(move)}
                      onDwell={handleDwell}
                      onLeave={handleLeave}
                      onContextAnswer={handleContextAnswer}
                      onHintCountry={chooseHintCountry}
                      onPrepare={() => handlePrepare(move)}
                      onEditPack={handleEditPack}
                      onReviewPack={() => actorRef.current.send({ type: 'HE_REVIEWS' })}
                      onApprovePack={() => {
                      actorRef.current.send({ type: 'HE_APPROVES' });
                      rememberPack(move);
                    }}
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
            )}
          </div>

          <FlaggedSection flagged={built.flaggedMoves.filter(move => move.id !== openId)} onKeep={handleKeepFlagged} onDrop={handleDropFlagged} />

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
            onClose={() => {
              focusRestore.current = 'about-me-trigger';
              setAboutOpen(false);
            }}
            onSave={handleSaveAboutMe}
          />
          {stateKey !== 'alternatives' && <UncheckedLines lines={snap.context.unchecked} />}
        </div>
      ) : null}
    </section>
  );
}

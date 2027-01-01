import { useEffect, useRef, useState } from 'react';
import { buildDirectionPack, type DirectionMove, type PackField } from './direction-data.ts';
import type { MoveRecord } from './direction-machine.ts';
import { Alert, Button, Input, Textarea } from './ui/index.ts';

function copyPlainText(text: string): Promise<boolean> {
  if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
    return navigator.clipboard.writeText(text).then(() => true, () => false);
  }
  return Promise.resolve(false);
}

function ApprovalDialog({
  open,
  move,
  onApprove,
  onCancel,
  onSkip,
}: {
  open: boolean;
  move: DirectionMove;
  onApprove: () => void;
  onCancel: () => void;
  onSkip: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (open && !el.open) el.showModal();
    if (!open && el.open) el.close();
  }, [open]);

  if (!open) return null;

  return (
    <dialog
      ref={ref}
      aria-labelledby="approve-pack-title"
      data-testid="approve-dialog"
      onCancel={e => { e.preventDefault(); onCancel(); }}
      className="fixed inset-0 z-50 m-auto max-h-[85dvh] w-[min(30rem,calc(100vw-2rem))] overflow-y-auto rounded-lg border border-border bg-surface p-0 text-text shadow-lg backdrop:bg-bg/80"
    >
      <div className="p-4 sm:p-6">
        <p className="text-xs uppercase tracking-wider text-text-muted">Your approval</p>
        <h3 id="approve-pack-title" className="mt-2 text-xl font-semibold">Approve this pack?</h3>
        <p className="mt-2 text-sm text-text-muted">{move.approvalNote}</p>
        <p className="mt-2 text-sm text-text">
          Approving marks this version ready for you. Nothing is submitted, sent, paid or signed.
        </p>
      </div>
      <div className="flex flex-wrap justify-end gap-2 border-t border-hairline px-4 py-3 sm:px-6">
        <Button type="button" variant="outline" onClick={onSkip}>Skip move</Button>
        <Button type="button" variant="outline" onClick={onCancel}>Keep editing</Button>
        <Button type="button" data-testid="approve-confirm" onClick={onApprove}>Approve pack</Button>
      </div>
    </dialog>
  );
}

export function DirectionPack({
  description,
  move,
  stateKey,
  approvedVersion,
  version,
  unchecked,
  restoredFields,
  onEdit,
  onReview,
  onApprove,
  onCancelReview,
  onSkip,
  onMoved,
  onConfirmationSeen,
  onNoConfirmation,
  onConfirmWentThrough,
  onOutcome,
  onFeedbackRecorded,
}: {
  description: string;
  move: DirectionMove;
  stateKey: string;
  approvedVersion: number | null;
  version: number;
  unchecked: ReadonlyArray<string>;
  restoredFields?: ReadonlyArray<PackField> | undefined;
  onEdit: () => void;
  onReview: () => void;
  onApprove: () => void;
  onCancelReview: () => void;
  onSkip: () => void;
  onMoved: (record: MoveRecord) => void;
  onConfirmationSeen: () => void;
  onNoConfirmation: () => void;
  onConfirmWentThrough: () => void;
  onOutcome: (outcome: 'declined' | 'nextStage' | 'waiting') => void;
  onFeedbackRecorded: (feedback: string) => void;
}) {
  const initialPack = buildDirectionPack(description, move);
  const [fields, setFields] = useState<ReadonlyArray<PackField>>(restoredFields ?? initialPack.fields);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [feedback, setFeedback] = useState('');
  const approvalCurrent = approvedVersion !== null && approvedVersion === version;

  useEffect(() => {
    setFields(restoredFields ?? buildDirectionPack(description, move).fields);
    setCopiedId(null);
  }, [description, move.id, restoredFields]);

  const updateField = (id: string, text: string) => {
    setFields(prev => prev.map(f => (f.id === id ? { ...f, text } : f)));
    if (stateKey === 'packPreview' || stateKey === 'approved' || stateKey === 'awaitingApproval') onEdit();
  };

  const copyField = (field: PackField) => {
    void copyPlainText(field.text).then(() => {
      setCopiedId(field.id);
    });
  };

  const showFields = stateKey === 'packPreview' || stateKey === 'awaitingApproval' || stateKey === 'approved';
  const showHandoff = stateKey === 'approved' && approvalCurrent;
  const showPostMove = stateKey === 'moved' || stateKey === 'needsCheck' || stateKey === 'watching' || stateKey === 'waiting' || stateKey === 'declined' || stateKey === 'nextStage' || stateKey === 'captured';

  return (
    <div className="mt-4 grid gap-4 border-t border-hairline pt-4" data-testid="direction-pack">
      <div>
        <h4 className="text-sm font-semibold text-text">Research and limits</h4>
        <ul className="mt-1 grid gap-1 text-sm text-text-muted">
          {(unchecked.length > 0 ? unchecked : ['Company facts not checked: no research source connected', 'Finances: Unknown']).map(line => (
            <li key={line}>{line}</li>
          ))}
        </ul>
      </div>

      {showFields && (
        <div className="grid gap-4">
          <p className="text-xs text-text-muted" role="status" aria-live="polite" data-testid="copy-status">
            {copiedId ? `Copied ${fields.find(f => f.id === copiedId)?.label ?? 'field'}.` : 'Each field copies on its own as plain text.'}
          </p>
          {fields.map(field => (
            <div key={field.id} className="grid gap-2" data-testid={`pack-field-${field.id}`}>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <label htmlFor={`pack-${move.id}-${field.id}`} className="text-sm font-semibold text-text">
                  {field.label}
                </label>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  data-testid={`copy-${field.id}`}
                  onClick={() => copyField(field)}
                >
                  Copy {field.label}
                </Button>
              </div>
              <Textarea
                id={`pack-${move.id}-${field.id}`}
                rows={3}
                className="min-h-24"
                value={field.text}
                onChange={e => updateField(field.id, e.target.value)}
              />
            </div>
          ))}

          <div>
            <h4 className="text-sm font-semibold text-text">Honest gaps and decisions left</h4>
            <ul className="mt-1 grid gap-1 text-sm text-text-muted">
              {initialPack.gaps.map(gap => <li key={gap}>{gap}</li>)}
            </ul>
          </div>

          {!approvalCurrent && (
            <div className="flex flex-wrap items-center gap-3">
              <Button type="button" data-testid="review-pack" onClick={onReview}>
                Review and approve pack
              </Button>
              <span className="text-xs text-text-muted">Nothing is submitted or sent.</span>
            </div>
          )}
        </div>
      )}

      <ApprovalDialog
        open={stateKey === 'awaitingApproval'}
        move={move}
        onApprove={onApprove}
        onCancel={onCancelReview}
        onSkip={onSkip}
      />

      {showHandoff && (
        <div className="grid gap-3 rounded-lg border border-border bg-bg p-4" data-testid="handoff-box">
          <p className="text-sm font-semibold text-text">Pack approved (v{version}). Your move:</p>
          <div>
            {move.actionUrl ? (
              <a
                href={move.actionUrl}
                target="_blank"
                rel="noopener noreferrer"
                data-testid="handoff-action"
                className="handoff-ring inline-flex min-h-11 items-center rounded-md bg-accent px-4 py-2 text-sm font-semibold text-text-on-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
              >
                {move.handoffLabel}
              </a>
            ) : (
              <span
                data-testid="handoff-action"
                className="handoff-ring inline-flex min-h-11 items-center rounded-md border border-accent bg-surface px-4 py-2 text-sm font-semibold text-text"
              >
                {move.handoffLabel}
              </span>
            )}
          </div>
          <p className="text-xs text-text-muted">
            Editing any pack field above clears approval. Record the move only after you act.
          </p>
          <div className="flex flex-wrap gap-2">
            <Button type="button" variant="outline" data-testid="record-person-word" onClick={() => onMoved('personWord')}>
              I made this move
            </Button>
            <Button type="button" variant="outline" data-testid="record-confirmation" onClick={() => onMoved('destinationConfirmation')}>
              Destination confirmed it
            </Button>
          </div>
        </div>
      )}

      {showPostMove && (
        <div className="grid gap-3 rounded-lg border border-border bg-bg p-4" data-testid="track-box">
          {stateKey === 'moved' && (
            <>
              <p className="text-sm font-semibold text-text">Move recorded. Did you receive a confirmation?</p>
              <div className="flex flex-wrap gap-2">
                <Button type="button" variant="outline" data-testid="confirm-seen" onClick={onConfirmationSeen}>
                  Confirmation received
                </Button>
                <Button type="button" variant="outline" data-testid="no-confirm" onClick={onNoConfirmation}>
                  No confirmation yet
                </Button>
              </div>
            </>
          )}
          {stateKey === 'needsCheck' && (
            <>
              <Alert tone="warn">No confirmation seen yet. Check your mail or the destination before assuming it went through.</Alert>
              <div>
                <Button type="button" variant="outline" data-testid="he-confirms" onClick={onConfirmWentThrough}>
                  Confirm it went through
                </Button>
              </div>
            </>
          )}
          {(stateKey === 'watching' || stateKey === 'waiting') && (
            <>
              <p className="text-sm font-semibold text-text">
                {stateKey === 'waiting' ? 'Still waiting for a reply.' : 'Watching for an outcome.'}
              </p>
              <div className="flex flex-wrap gap-2">
                <Button type="button" variant="outline" data-testid="outcome-next" onClick={() => onOutcome('nextStage')}>
                  Next stage
                </Button>
                <Button type="button" variant="outline" data-testid="outcome-declined" onClick={() => onOutcome('declined')}>
                  Declined
                </Button>
                {stateKey === 'watching' && (
                  <Button type="button" variant="outline" data-testid="outcome-waiting" onClick={() => onOutcome('waiting')}>
                    No reply yet
                  </Button>
                )}
              </div>
            </>
          )}
          {stateKey === 'declined' && (
            <div className="grid gap-2">
              <label className="grid gap-1 text-sm">
                Optional note on what to change next (stays local)
                <Input value={feedback} onChange={e => setFeedback(e.target.value)} placeholder="e.g. Highlight storage projects earlier" />
              </label>
              <div>
                <Button type="button" variant="outline" data-testid="save-feedback" onClick={() => onFeedbackRecorded(feedback)}>
                  Record note
                </Button>
              </div>
            </div>
          )}
          {stateKey === 'nextStage' && (
            <p className="text-sm font-semibold text-text" data-testid="outcome-done">Next stage recorded.</p>
          )}
          {stateKey === 'captured' && (
            <p className="text-sm font-semibold text-text" data-testid="outcome-done">Feedback note recorded.</p>
          )}
        </div>
      )}
    </div>
  );
}

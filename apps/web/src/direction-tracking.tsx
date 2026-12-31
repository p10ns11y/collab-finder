import { useState } from 'react';
import { KIND_LABEL } from './direction-catalog.ts';
import { exportTrackedJson, type TrackedMove, type TrackOutcome } from './tracking-store.ts';
import { Button } from './ui/index.ts';

function formatOutcome(outcome: TrackOutcome): string {
  return outcome === 'needsCheck' ? 'Check before you apply' : outcome;
}

export function DirectionTracking({
  optedIn,
  records,
  onOptIn,
  onDelete,
}: {
  optedIn: boolean;
  records: ReadonlyArray<TrackedMove>;
  onOptIn: () => void;
  onDelete: () => void;
}) {
  const [exported, setExported] = useState<string | null>(null);

  const handleExport = () => {
    const json = exportTrackedJson(records);
    setExported(json);
    try {
      const blob = new Blob([json], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = 'kanithanj-tracking.json';
      a.click();
      URL.revokeObjectURL(url);
    } catch {
      return;
    }
  };

  return (
    <section aria-label="Local tracking" data-testid="tracking-section" className="rounded-md border border-hairline bg-raised p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-base font-semibold text-text">Local tracking</h3>
          <p className="mt-1 text-xs text-muted">
            {optedIn
              ? 'Saved in this browser only. No account and no server.'
              : 'Nothing is saved in this browser until you opt in.'}
          </p>
        </div>
        {!optedIn && (
          <Button type="button" variant="outline" size="sm" data-testid="tracking-opt-in" onClick={onOptIn}>
            Save tracking locally
          </Button>
        )}
      </div>

      {optedIn && (
        <div className="mt-3 grid gap-3 border-t border-hairline pt-3">
          {records.length === 0 ? (
            <p className="text-sm text-muted">No recorded moves yet. Moves you record appear here.</p>
          ) : (
            <ul className="grid gap-2" data-testid="tracked-list">
              {records.map(rec => (
                <li key={rec.id} className="flex flex-wrap items-baseline justify-between gap-2 text-sm">
                  <span className="font-semibold text-text">
                    {rec.title} · {KIND_LABEL[rec.kind]}
                  </span>
                  <span className="text-xs text-muted">
                    {formatOutcome(rec.outcome)}{rec.feedback ? ` · ${rec.feedback}` : ''}
                  </span>
                </li>
              ))}
            </ul>
          )}

          <div className="flex flex-wrap gap-2">
            <Button type="button" variant="outline" size="sm" data-testid="tracking-export" onClick={handleExport}>
              Export JSON
            </Button>
            <Button
              type="button"
              variant="outline"
              size="sm"
              data-testid="tracking-delete"
              onClick={() => {
                setExported(null);
                onDelete();
              }}
            >
              Delete saved records
            </Button>
          </div>

          {exported && (
            <details className="rounded-md border border-hairline bg-surface px-3 py-2" data-testid="tracking-json-preview">
              <summary className="flex min-h-11 cursor-pointer items-center text-xs font-semibold text-text">
                Exported JSON
              </summary>
              <pre className="mt-2 max-h-48 overflow-auto text-xs text-muted">{exported}</pre>
            </details>
          )}
        </div>
      )}
    </section>
  );
}

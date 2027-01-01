import { Button } from './ui/index.ts';
import type { DestinationKind } from './direction-machine.ts';
import {
  COUNTRY_QUESTION,
  NEUTRAL_HINT,
  hintLocaleOf,
  profileAsOf,
  profileIsStale,
  shownHint,
  staleCheckedLine,
  type HintLocale,
} from './locale-hint.ts';
import type { AboutMe } from './tracking-store.ts';

export function LocaleHintPanel({
  kind,
  description,
  aboutMe,
  chosen,
  onChoose,
}: {
  kind: DestinationKind;
  description: string;
  aboutMe: AboutMe;
  chosen: HintLocale | null;
  onChoose: (locale: HintLocale) => void;
}) {
  const locale = hintLocaleOf(description, aboutMe, chosen);
  if (!locale) {
    return (
      <div className="mt-2 mb-3 grid min-w-0 gap-2" data-testid="locale-hint">
        <p className="text-sm text-text break-words" data-testid="locale-hint-line">{NEUTRAL_HINT}</p>
        <fieldset className="grid min-w-0 gap-2">
          <legend className="text-sm text-text">{COUNTRY_QUESTION}</legend>
          <div className="flex flex-wrap gap-2">
            <Button type="button" variant="outline" size="sm" data-testid="hint-country-sweden" onClick={() => onChoose('SE')}>
              Sweden
            </Button>
            <Button type="button" variant="outline" size="sm" data-testid="hint-country-united-states" onClick={() => onChoose('US')}>
              United States
            </Button>
          </div>
        </fieldset>
      </div>
    );
  }
  const hint = shownHint(locale, kind);
  const asOf = profileAsOf(locale);
  const stale = profileIsStale(asOf);
  if (!hint && !stale) return null;
  return (
    <div className="mt-2 mb-3 grid min-w-0 gap-1" data-testid="locale-hint">
      {hint && <p className="text-sm text-text break-words" data-testid="locale-hint-line">{hint.text}</p>}
      {stale && <p className="text-sm text-text-muted tabular-nums" data-testid="locale-hint-checked">{staleCheckedLine(asOf)}</p>}
    </div>
  );
}

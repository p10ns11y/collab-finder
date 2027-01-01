import { Select } from './ui/index.ts';
import type { DestinationKind } from './direction-machine.ts';
import {
  COUNTRY_QUESTION,
  NEUTRAL_HINT,
  hintLocaleOf,
  localeFromPlace,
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
  const fromPlace = localeFromPlace(description, aboutMe);
  const locale = hintLocaleOf(description, aboutMe, chosen);
  const hint = locale ? shownHint(locale, kind) : null;
  const askCountry = !fromPlace;
  if (!hint && !askCountry) return null;
  const asOf = locale ? profileAsOf(locale) : '';
  const stale = Boolean(hint && locale && profileIsStale(asOf));
  return (
    <div className="mt-2 grid min-w-0 gap-2" data-testid="locale-hint">
      {!locale && <p className="text-sm text-text break-words" data-testid="locale-hint-line">{NEUTRAL_HINT}</p>}
      {hint && <p className="text-sm text-text break-words" data-testid="locale-hint-line">{hint.text}</p>}
      {stale && <p className="text-sm text-text-muted tabular-nums" data-testid="locale-hint-checked">{staleCheckedLine(asOf)}</p>}
      {askCountry && (
        <label className="grid min-w-0 gap-1 text-sm text-text">
          <span>{COUNTRY_QUESTION}</span>
          <Select
            data-testid="hint-country"
            value={chosen ?? ''}
            onChange={event => {
              const value = event.target.value;
              if (value === 'SE' || value === 'US') onChoose(value);
            }}
          >
            <option value="" disabled>
              Choose a country
            </option>
            <option value="SE">Sweden</option>
            <option value="US">United States</option>
          </Select>
        </label>
      )}
    </div>
  );
}

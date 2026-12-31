export function UncheckedLines({ lines }: { lines: ReadonlyArray<string> }) {
  if (lines.length === 0) return null;
  return (
    <ul data-testid="not-checked" className="grid gap-1 text-sm text-text-muted">
      {lines.map(line => <li key={line}>{line}</li>)}
    </ul>
  );
}

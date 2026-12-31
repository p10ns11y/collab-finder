export function UncheckedLines({ lines, className }: { lines: ReadonlyArray<string>; className?: string }) {
  if (lines.length === 0) return null;
  return (
    <ul data-testid="not-checked" className={className ?? 'grid gap-1 text-sm text-text-muted'}>
      {lines.map(line => <li key={line}>{line}</li>)}
    </ul>
  );
}

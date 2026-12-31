const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'] as const;

export function formatDateShort(iso: string | null): string {
  if (!iso) return 'Unknown';
  const t = Date.parse(iso);
  if (!Number.isFinite(t)) return 'Unknown';
  const d = new Date(t);
  const month = MONTHS[d.getUTCMonth()];
  if (!month) return 'Unknown';
  return `${d.getUTCDate()} ${month} ${d.getUTCFullYear()}`;
}

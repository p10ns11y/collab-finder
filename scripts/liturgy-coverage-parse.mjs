export function parseCoverageReport(report) {
  const rows = [];
  for (const line of report.split('\n')) {
    const match = line.match(/([A-Za-z0-9._/-]+\.(?:ts|js|mjs))\s*\|\s*([0-9.]+)\s*\|/);
    if (!match) continue;
    rows.push({ file: match[1], line: Number(match[2]) });
  }
  return rows;
}

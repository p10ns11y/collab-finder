import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const xml = resolve(root, '.tmp/lizard-ts.xml');
const cov = resolve(root, '.tmp/liturgy-cov.json');

const coverage = spawnSync('bash', ['scripts/liturgy-guard-coverage.sh'], { cwd: root, encoding: 'utf8' });
process.stdout.write(coverage.stdout ?? '');
process.stderr.write(coverage.stderr ?? '');
if (coverage.status !== 0) process.exit(coverage.status ?? 1);
if (!existsSync(cov)) {
  console.error('CRAP needs coverage JSON from liturgy:coverage');
  process.exit(1);
}

mkdirSync(resolve(root, '.tmp'), { recursive: true });
const lizard = spawnSync('bash', ['-lc', `source scripts/ensure-lizard.sh && python3 - <<'PY'
import xml.etree.ElementTree as ET
from pathlib import Path
import lizard

roots = [Path("packages/core/src"), Path("apps/web/src")]
paths = []
for root in roots:
    paths.extend(str(p) for p in root.rglob("*") if p.suffix in {".ts", ".tsx"} and p.is_file())
analyzed = list(lizard.analyze_files(paths))
cpp = ET.Element("cppncss")
measure = ET.SubElement(cpp, "measure", {"type": "File"})
labels = ET.SubElement(measure, "labels")
for name in ("Nr.", "NCSS", "CCN", "Functions"):
    lab = ET.SubElement(labels, "label")
    lab.text = name
for i, item in enumerate(analyzed, 1):
    node = ET.SubElement(measure, "item", {"name": item.filename})
    values = [str(i), str(item.nloc), str(item.CCN), str(max(1, len(item.function_list)))]
    for value in values:
        val = ET.SubElement(node, "value")
        val.text = value
ET.ElementTree(cpp).write(".tmp/lizard-ts.xml", encoding="utf-8", xml_declaration=True)
print(f"lizard files {len(analyzed)}")
if len(analyzed) == 0:
    raise SystemExit("lizard analyzed no TypeScript files")
PY`], { cwd: root, encoding: 'utf8' });
process.stdout.write(lizard.stdout ?? '');
process.stderr.write(lizard.stderr ?? '');
if (lizard.status !== 0) process.exit(lizard.status ?? 1);

const maxMean = process.env.LITURGY_CRAP_MAX_MEAN ?? '80';
const crap = spawnSync(
  'python3',
  ['dx/crap_report.py', '--lizard-xml', xml, '--rust-cov', cov, '--out-md', '.tmp/crap-report.md', '--max-mean', maxMean],
  { cwd: root, encoding: 'utf8' },
);
process.stdout.write(crap.stdout ?? '');
process.stderr.write(crap.stderr ?? '');
if (crap.status !== 0) process.exit(crap.status ?? 1);
if ((crap.stdout ?? '').includes('Files analyzed (Lizard): **0**')) {
  console.error('CRAP analyzed zero files');
  process.exit(1);
}

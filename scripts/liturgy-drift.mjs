import { spawnSync } from 'node:child_process';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { createActor } from 'xstate';
import { directionMachine, stateKeyOf } from '../apps/web/src/direction-machine.ts';
import { flowMachine } from '../apps/web/src/flow.ts';

const root = resolve(import.meta.dirname, '..');
const invariants = readFileSync(resolve(root, 'docs/invariants.md'), 'utf8');
const ids = [...new Set([...invariants.matchAll(/\b(?:INV|TR)-\d{3}\b/g)].map(match => match[0]))];
if (ids.length === 0) {
  console.error('no invariant or transition IDs to match');
  process.exit(1);
}

function collectTestFiles(dir) {
  const files = [];
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) files.push(...collectTestFiles(full));
    else if (name.endsWith('.test.ts') || name.endsWith('.test.mjs')) files.push(full);
  }
  return files.sort();
}

const layers = ['tests/bdd', 'tests/tdd', 'tests/mbt', 'tests/pbt'];
for (const layer of layers) {
  const dir = resolve(root, layer);
  let files = [];
  try {
    files = collectTestFiles(dir);
    if (layer === 'tests/bdd') {
      files = readdirSync(dir).filter(name => name.endsWith('.spec.ts') || name.endsWith('.test.ts'));
    }
  } catch {
    console.error(`missing ${layer}`);
    process.exit(1);
  }
  if (files.length === 0) {
    console.error(`empty layer ${layer}`);
    process.exit(1);
  }
}

const testFiles = [...collectTestFiles(resolve(root, 'tests/mbt')), ...collectTestFiles(resolve(root, 'tests/pbt'))];
const run = spawnSync(
  'node',
  [
    '--experimental-strip-types',
    '--disable-warning=ExperimentalWarning',
    '--import',
    resolve(root, 'scripts/liturgy-register.mjs'),
    '--test',
    '--test-reporter=tap',
    ...testFiles,
  ],
  { cwd: root, encoding: 'utf8' },
);

const tap = `${run.stdout ?? ''}\n${run.stderr ?? ''}`;
if (run.status !== 0) {
  console.error('drift: MBT/PBT test run failed');
  process.stderr.write(tap);
  process.exit(run.status ?? 1);
}

const passingTestNames = [];
for (const line of tap.split('\n')) {
  const match = line.match(/^\s*ok \d+ - (.+?)(?:\s+#\s*(.*))?$/);
  if (!match) continue;
  const directive = (match[2] ?? '').toUpperCase();
  if (directive.startsWith('SKIP') || directive.startsWith('TODO')) continue;
  passingTestNames.push(match[1].trim());
}

const missingIds = ids.filter(id => {
  const pattern = new RegExp(`\\b${id}\\b`);
  return !passingTestNames.some(name => pattern.test(name));
});

const directionStates = new Set();
const directionEvents = new Set();
const actor = createActor(directionMachine).start();
void stateKeyOf(actor.getSnapshot().value);
const machineStates = directionMachine.config.states ?? {};
for (const [stateName, node] of Object.entries(machineStates)) {
  if (node && typeof node === 'object' && 'states' in node && node.states) {
    for (const child of Object.keys(node.states)) directionStates.add(`${stateName}.${child}`);
  } else {
    directionStates.add(stateName);
  }
  if (node && typeof node === 'object' && 'on' in node && node.on) {
    for (const eventName of Object.keys(node.on)) directionEvents.add(eventName);
  }
}

const flowStates = Object.keys(flowMachine.config.states ?? {});
const flowEvents = new Set();
for (const node of Object.values(flowMachine.config.states ?? {})) {
  if (node && typeof node === 'object' && 'on' in node && node.on) {
    for (const eventName of Object.keys(node.on)) flowEvents.add(eventName);
  }
}

const missingStates = [...directionStates, ...flowStates].filter(name => !new RegExp(`\\b${name.replace('.', '\\.')}\\b`).test(invariants));
const missingEvents = [...directionEvents, ...flowEvents].filter(name => !new RegExp(`\\b${name}\\b`).test(invariants));

const errors = [];
if (missingIds.length > 0) errors.push(`drift: missing passing test names for IDs: ${missingIds.join(', ')}`);
if (missingStates.length > 0) errors.push(`drift: states undeclared in docs/invariants.md: ${missingStates.join(', ')}`);
if (missingEvents.length > 0) errors.push(`drift: events undeclared in docs/invariants.md: ${missingEvents.join(', ')}`);

if (errors.length > 0) {
  for (const msg of errors) console.error(msg);
  process.exit(1);
}

console.log(`drift matched ${ids.length}/${ids.length} IDs across ${passingTestNames.length} passing tests`);

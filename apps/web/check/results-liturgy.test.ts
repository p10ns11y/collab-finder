import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createActor } from 'xstate';
import { resultsMachine } from '../src/results-machine.ts';

const intent = JSON.parse(readFileSync(new URL('../../../docs/liturgy/results-intent.json', import.meta.url), 'utf8')) as {
  initial: string;
  states: string[];
  transitions: Array<{ from: string; event: string; to: string }>;
};

test('results workflow matches the intended state graph', () => {
  const machine = resultsMachine;
  const states = Object.keys(machine.config.states ?? {}).sort();
  assert.deepEqual(states, [...intent.states].sort());
  assert.equal(machine.config.initial, intent.initial);
  const actual: string[] = [];
  for (const [from, node] of Object.entries(machine.config.states ?? {})) {
    for (const [event, target] of Object.entries(node.on ?? {})) {
      const to = typeof target === 'string' ? target : (target as { target: string }).target;
      actual.push(`${from}|${event}|${to}`);
    }
  }
  const want = intent.transitions.map(t => `${t.from}|${t.event}|${t.to}`).sort();
  assert.deepEqual(actual.sort(), want);
  const actor = createActor(resultsMachine).start();
  actor.send({ type: 'MATCHED' });
  assert.equal(actor.getSnapshot().value, 'results');
  actor.send({ type: 'OPEN_ROLE', id: 'r1' });
  assert.equal(actor.getSnapshot().value, 'detail');
  actor.send({ type: 'CLOSE' });
  actor.send({ type: 'OPEN_FILTERS' });
  assert.equal(actor.getSnapshot().value, 'filters');
  actor.send({ type: 'CLOSE' });
  actor.send({ type: 'EDIT' });
  assert.equal(actor.getSnapshot().value, 'ask');
});

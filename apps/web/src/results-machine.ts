import { setup } from 'xstate';

export type ResultsEvent =
  | { type: 'ASK' }
  | { type: 'MATCHED' }
  | { type: 'OPEN_ROLE'; id: string }
  | { type: 'CLOSE' }
  | { type: 'OPEN_FILTERS' }
  | { type: 'SHOW_MORE' }
  | { type: 'EDIT' };

export const resultsMachine = setup({
  types: { context: {} as { roleId: string | null; more: boolean }, events: {} as ResultsEvent },
}).createMachine({
  id: 'results',
  initial: 'ask',
  context: { roleId: null, more: false },
  states: {
    ask: { on: { MATCHED: { target: 'results' } } },
    results: {
      on: {
        OPEN_ROLE: { target: 'detail', actions: [] },
        OPEN_FILTERS: { target: 'filters' },
        SHOW_MORE: { target: 'results' },
        EDIT: { target: 'ask' },
        MATCHED: { target: 'results' },
      },
    },
    detail: {
      on: {
        CLOSE: { target: 'results' },
        OPEN_ROLE: { target: 'detail' },
        EDIT: { target: 'ask' },
      },
    },
    filters: {
      on: {
        CLOSE: { target: 'results' },
        EDIT: { target: 'ask' },
        MATCHED: { target: 'results' },
      },
    },
  },
});

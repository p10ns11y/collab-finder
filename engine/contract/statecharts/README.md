# statecharts

One JSON definition per chart. Guards are referred to by name, so the files hold no code.

- `app.json`: the shell. Parallel regions `Session`, `Nav` (deep history under `main`), `Mode`, `Command`.
- `profile-queue.json`: the confirm queue (shallow history under `reviewing`).
- `claim.json`: one instance per claim: `missing → check → verified / rejected / superseded`, `verified → check | superseded`.
- `first-run.json`: welcome → consent → sources (parallel: linkedin, github) → build → confirm → preferences → gold labels → done. Guards read from the database (`Store::first_run_guards`).

The core (`crates/app`, Rust) runs these charts and persists every transition to SQLite.
The lab loads the same JSON with XState `createMachine` (`surfaces/lab/src/charts.ts`).
`paths/*.jsonl` holds generated event paths with the configuration after each event; the Rust and
XState tests both replay them, so the two runtimes can't drift apart.
Regenerate with `UPDATE_PATHS=1 cargo test -p kanithanj-app --test parity`.

Supported subset: hierarchy, parallel, shallow and deep history, named guards, entry/exit/transition
actions by name, final states, targets as `sibling`, `sibling.child`, `.child` or `#id.path`.
No `after` timers: those become `durable_timer` rows in a later session.

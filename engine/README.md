# Engine

The engine holds the hiring-study rules that kanithanj uses to read job postings, apply ranking and selection, and explain why a posting fits. This folder is a standalone Cargo workspace, separate from `src-tauri`.

## Crates

- `crates/core` (`kanithanj-core`) — ingest, ranking, stale, duplicate, same-firm and dedupe rules, and evidence-backed reasons. It depends on `kanithanj-s1`.
- `crates/s1` (`kanithanj-s1`) — System 1 decision policy and the provider trait.
- `crates/eval` (`kanithanj-eval`) — offline harness over 50 synthetic postings, labels, and a committed scoreboard.
- `crates/app` (`kanithanj-app`) — local state, search, and the `kanithanj-acp` binary the ACP bridge runs.
- `crates/cli` (`kanithanj-cli`) — command-line find, rank, prepare, and record steps. It never submits, sends, pays, or signs.

Tests read synthetic fixtures under `crates/core/tests/fixtures`, `core/tests/fixtures`, `contract/`, `cv/`, `docs/ROUTING.md`, and `eval/`. Those fixtures use an invented persona and fictional firms.

## Build and test

Needs a current stable Rust toolchain.

```sh
cd engine
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo machete
cargo build -p kanithanj-app --bin kanithanj-acp
```

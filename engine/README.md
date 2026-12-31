# Engine

The engine holds the hiring-study rules that kanithanj uses to read job postings, apply ranking and selection, and explain why a posting fits. This folder currently contains two library crates. Command-line, desktop, eval, and apply surfaces land in later pull requests.

## Crates

- `crates/core` (`kanithanj-core`) — ingest, ranking, stale, duplicate, same-firm and dedupe rules, and evidence-backed reasons. It depends on `kanithanj-s1`.
- `crates/s1` (`kanithanj-s1`) — System 1 decision policy and the provider trait.

Tests read synthetic fixtures under `crates/core/tests/fixtures`, `core/tests/fixtures`, `contract/`, `docs/ROUTING.md`, and `eval/ranking-quality`. Those fixtures use an invented persona and fictional firms.

## Build and test

Needs a current stable Rust toolchain.

```sh
cd engine
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

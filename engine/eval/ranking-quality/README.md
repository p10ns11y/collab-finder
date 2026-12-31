# Ranking-quality fixtures (K3)

Frozen, synthetic fixture set used by `kanithanj ranking-quality` and the `ranking-quality` CI job.

The fixture profile is an invented persona (Alex Example facts, Example City, English only). The roles are paraphrased, fictional job texts at invented firms. There is no real CV, phone, email or home path in this folder.

## How the labels were frozen

1. The role texts and the fixture profile were written first.
2. Each role was labelled `strong`, `mid`, `weak` or `off-role` from that text, before any `text_fit` score was computed.
3. `labels.canonical.json` is the id-and-band list, sorted by id, compact JSON plus a trailing newline. `labels.sha256` is the SHA-256 of that file. The runner recomputes the hash and fails if it does not match.

Changing a band, or adding or removing a role, needs a new canonical file and a new hash. Do not retune labels after looking at scores. If a clearly labelled pair inverts, fix the role text so it is a clearer example of that band, or fix the scorer, not the label.

## Pair rule

Every higher band must score strictly above every lower band: `strong > mid > weak > off-role`. Same-band ties are allowed. CI fails on any inversion, a missing numeric score, or a missing why line. The report prints pairwise ordering accuracy with n (the number of cross-band pairs).

## Run

```
cargo build -p kanithanj-cli
./target/debug/kanithanj ranking-quality --fixtures eval/ranking-quality
```

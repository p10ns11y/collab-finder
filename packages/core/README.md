# @kanithanj/core (v1)

```mermaid
flowchart LR
  W[web page] --> M[match]
  C[CLI scripts/match.ts] --> R[runMatch: zod input] --> M
  P[MCP scripts/mcp.ts<br/>tool match_roles] --> R
  M --> O[3 groups, same ids on every surface]
```

```mermaid
stateDiagram-v2
  [*] --> drafted
  drafted --> filled: driver.fill
  filled --> awaiting_submit
  awaiting_submit --> submitting: posting in ApprovedBatch
  awaiting_submit --> rejected
  submitting --> submitted: driver.submit then record
  submitting --> needs_check: crash before record (resume)
  needs_check --> submitted: owner confirms
  needs_check --> rejected: owner reconciles
  submitted --> rejected
  submitted --> interview
```

Sign a batch with `ssh-keygen -Y sign -f <his key> -n kanithanj-approve batch.json` (this writes `batch.json.sig`).
The owner installs the public key once with `sudo install -o root -m 644 key.pub /etc/kanithanj/allowed_signers`.
That file is `owner namespaces="kanithanj-approve"` plus the key. Apply reads only this path.

Signature algorithm: a batch carries `"alg":"ed25519-v1"`, inside the signed bytes, so editing or stripping it breaks the signature. A batch with no `alg` reads as `ed25519-v1`. A key line may end with `alg=ed25519-v1`. Only Ed25519 key lines are accepted. Any other key type, `cert-authority` line, or unknown `alg` is refused with `unknown-algorithm`. See `src/approval-sig.ts`.

| command | does |
|---|---|
| `node scripts/match.ts --description "…" [--goal …] [--likes …] [--region SE,EU] [--pool path]` | match from flags, JSON out |
| `echo '{"description":"…"}' \| node scripts/match.ts` | match from stdin |
| `KANITHANJ_POOL=path node scripts/mcp.ts` | MCP stdio server, one read-only tool `match_roles` |

MCP client entry: `{"command": "node", "args": ["<repo>/packages/core/scripts/mcp.ts"], "env": {"KANITHANJ_POOL": "<local pool path>"}}`.

| check | where |
|---|---|
| core = CLI = MCP on golden inputs | `test/surfaces.test.ts` |
| page ids = core ids on golden inputs | `apps/web/tests/web.spec.ts` |
| crash anywhere, resume: 0 duplicate entries, ≤ 1 submit, only approved | `test/ledger.test.ts`, `spec/tla/ApplyLedger.tla` |
| posting id = `source:ATS id`, never the URL | `test/spine.test.ts` |

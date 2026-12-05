# Owner-approval signature algorithm field

Evidence for the `alg` field on approval batches and key lines. Code: `packages/core/src/approval-sig.ts`.

## Records and defaults

| record | where | field | default when absent |
|---|---|---|---|
| approval batch | JSON file signed with `ssh-keygen -Y sign` | `"alg":"ed25519-v1"` | `ed25519-v1` |
| key line | root-owned `allowed_signers` | trailing `alg=ed25519-v1` | `ed25519-v1` from the `ssh-ed25519` key type |

No database is involved, so there is no migration. Existing batches and key lines are not rewritten. The ledger entry format is unchanged.

## Rules

- `SignatureAlg` is a closed union, today `ed25519-v1`. A new variant forces a compile error in the key-type table.
- Parsing is exact: `ED25519-V1`, `ed25519-v2`, `mldsa65-ed25519-v1`, empty, null and non-strings are refused as `unknown-algorithm`.
- `alg` sits inside the signed bytes. Editing, adding or stripping it fails as `signature`.
- The key type is the token after the principal and an optional options token, and it must equal `ssh-ed25519` exactly. A later `ssh-ed25519` in the comment does not count. Any other type, any `cert-authority` line, any `alg=` tag that disagrees with the key type, and any unbalanced quote refuses the whole file as `unknown-algorithm`.
- Before this change `ssh-keygen -Y verify` accepted an ECDSA key in the pin (checked by hand). It is now refused.
- Old code ignores the extra field and the key-line tag, so reverting the commit keeps new records valid.

## Tests (`test/approval-sig.test.ts`, 11)

1. enum has one live variant and parses exact names only
2. record with no `alg` reads as `ed25519-v1` and verifies
3. new records carry `alg` and verify against tagged and untagged key lines
4. unknown or malformed `alg` in a validly signed record is refused
5. editing, adding or stripping `alg` fails verification
6. ECDSA, RSA, mixed and `cert-authority` key lines are refused
7. key tags naming another or unknown algorithm, and unbalanced quotes, are refused
8. empty key file, wrong Ed25519 key and non-object record are refused
9. verification returns the exact bytes it parsed
10. a `webauthn-sk-ecdsa-sha2-nistp256@openssh.com` line, including an options-prefixed one, whose comment contains `ssh-ed25519`, is refused
11. `verifySigned` returns the verified bytes; a reader that yields different bytes on a second read fails this test

`test/ledger.test.ts` now builds batches with `approvalRecord`. Its end-to-end cases stop at `missing-key` because the pin path `/etc/kanithanj/allowed_signers` is fixed by design and not written here.

## Self-review

| area | finding | action |
|---|---|---|
| downgrade | A batch with `alg` stripped fails the signature. A legacy batch with no `alg` verifies as `ed25519-v1` by design. | Residual: when ML-DSA-65 + Ed25519 is enabled, `ed25519-v1` must leave the accepted set or get a cutoff date, or an Ed25519-only forger can sign a legacy-shaped batch. Not built, no hybrid yet. |
| key vs record | The batch `alg` must be among the key line algorithms. Today all are Ed25519. | Mismatch returns `signature`. |
| default handling | Default applies only when the property is absent. Present but null, empty or wrong type is refused. | Tested. |
| serde | Duplicate `alg` keys: last wins, both inside signed bytes. `__proto__` keys do not affect an own-property check. Lookalike casing is refused. | None needed. |
| parse vs verify | Algorithm is read from the same bytes that were verified, and `readApprovals` now parses those bytes. An injected reader that swaps the file after verify would have been invisible; the new test fails if the return re-reads. | Tested; mutation that returned `readBatch(batchFile)` died, then reverted. |
| key parser | The type is read by position, not by regex scan. A crafted `webauthn-…` line with `ssh-ed25519` in the comment is refused, with and without options. Unbalanced quotes and a quoted option containing key-type text stay refused or accepted as before. | Tested. |
| behaviour change | FIDO `sk-ssh-ed25519` keys and any non-Ed25519 pin are now refused. | Fail closed. Decision: Ed25519 stays and no key moves. |
| mutation check | Skipping the unknown-key-type refusal, and ignoring the record `alg`, each fail a test. | Reverted. |
| out of scope | No ML-DSA code, no key migration, no Cargo TLS dependency touched. | None. |

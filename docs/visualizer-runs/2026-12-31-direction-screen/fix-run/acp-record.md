# Fix-run raw ACP recordings (over 1 MB)

These files exceed 1 MB and are linked instead of committed into the repository.

## Rerun (final Visualizer fix pass)

- **Local path on `laptop-1`:** `~/dev/agentic-reactor/study-direction-1231/logs/fix-acp.jsonl`
- **Size:** `2.3 MB`
- **Format:** Redacted JSONL of `session/update` frames written by `VISUALIZER_ACP_RECORD` via `recordSessionUpdate` (`4bf0e6b`).
- **Summary metrics:** 3 SI turns (`17.8 s` understanding, `25.6 s` shaping, `560.5 s` edit), 205 tool calls, paused in `building` on unanswered consent prompt `appr-1` (`/usr/bin/chromium`) — not verified (see `fix-summary.json` and `journey/acp-trace.json`).

## Attempt 1 (stopped by Visualizer sandbox bug, fixed in `ca58591`)

- **Local path on `laptop-1`:** `~/dev/agentic-reactor/study-direction-1231/logs/fix-attempt1-acp.jsonl`
- **Size:** `2.3 MB`
- **Format:** Redacted JSONL of `session/update` frames.
- **Summary metrics:** 3 SI turns (`16.4 s` understanding, `31.6 s` shaping, `459.8 s` edit), 190 tool calls, paused in `building` on false-positive consent prompt `appr-1` (`cd ../..`) — fixed on `#281` in `ca58591` and logged in `GAPS.md` (`1ee8f57`).

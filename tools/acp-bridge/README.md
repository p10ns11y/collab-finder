# Local ACP bridge

This unpublished local script lets the public site at `https://kanithanj-ai.vercel.app` talk to an SI coding agent on the visitor's own machine. It is infrastructure only. It is not an npm package, has no `bin` entry, and is not released.

## Run

```bash
node tools/acp-bridge/bridge.ts --agent grok
```

`--agent` is `grok`, `claude` or `agy`. The command table lives in `agents.ts`.

The bridge binds WebSocket on `127.0.0.1` only, port **17321**. `--port` overrides the port for tests.

## Pairing

At startup the bridge prints a one-time pairing token. The page must send that token and an allowed `Origin`:

- `https://kanithanj-ai.vercel.app`
- `http://localhost:<port>` or `http://127.0.0.1:<port>` for local work

A missing or wrong token is rejected. The token is compared in constant time and is invalidated after the first successful pairing. A missing or other origin is rejected.

## Allowlist and refusals

Forwarded tools, named in `ALLOWED_TOOLS`:

- `find_roles`
- `tailor_cv`
- `show_apply_pack`
- `read_flow_state`
- `read_prepared_output`

Any call or tool whose name contains `submit`, `send`, `pay` or `sign` is refused with a JSON-RPC error. Anything not on the allowlist is refused. ACP permission requests are relayed to the page; the bridge waits for the page's answer and never auto-approves.

## Logging

No logs by default. `--debug` writes redacted metadata only: method names and sizes. Payloads, tokens and paths are not logged.

## Local only

The process listens on loopback. It is not published.

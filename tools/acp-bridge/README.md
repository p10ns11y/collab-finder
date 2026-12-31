# @kanithanj/acp-bridge

Local loopback bridge that lets `https://kanithanj-ai.vercel.app` talk to an SI coding agent on the visitor's own machine. The owner publishes this package after merge. This repository does not publish it.

## Install

Node 24 or newer.

```bash
npm install -g @kanithanj/acp-bridge
```

From a checkout, build first:

```bash
node tools/acp-bridge/build.mjs
node tools/acp-bridge/dist/bridge.js --agent grok
```

## Run

```bash
kanithanj-acp-bridge --agent grok
```

`--agent` is `grok`, `claude` or `agy`. The command table lives in `agents.ts` and ships compiled in `dist/agents.js`.

The bridge binds WebSocket on `127.0.0.1` only, port **17321**. `--port` overrides the port for tests.

## Pairing

At startup the bridge prints a one-time pairing token. The page must send that token and an allowed `Origin`:

- `https://kanithanj-ai.vercel.app`
- `http://localhost:<port>` or `http://127.0.0.1:<port>` for local work

A missing or wrong token is rejected. The token is compared in constant time and is invalidated after the first successful pairing. A missing or other origin is rejected.

## Origin allowlist

Only these origins may open the socket:

- exactly `https://kanithanj-ai.vercel.app`
- `http://localhost:<port>`
- `http://127.0.0.1:<port>`

## Tool allowlist and refusals

Forwarded tools, named in `ALLOWED_TOOLS`:

- `find_roles`
- `tailor_cv`
- `show_apply_pack`
- `read_flow_state`
- `read_prepared_output`

Forbidden names are matched as whole tokens split on `_`, `-`, `/`, `.` and camelCase. `submit`, `send`, `pay` and `sign` are refused. `design` and `assign` are not. Anything not on the allowlist is refused.

## Agent spawn, env and mode

The agent starts in a fresh empty temp directory, removed on exit. `session/new` and `session/load` `cwd` are rewritten to that directory.

The child env is `PATH`, `HOME`, plus only the auth keys listed here:

| Agent | Extra env | Start args | Read-only / plan mode |
| --- | --- | --- | --- |
| grok | `XAI_API_KEY` | `grok agent stdio` | No client-toggleable ACP read-only mode. The bridge does not pass `--always-approve`. |
| claude | `ANTHROPIC_API_KEY`, `CLAUDE_CODE_EXECUTABLE` | `claude-agent-acp` | After `session/new`, mode is set to `plan`. |
| agy | none beyond `PATH` and `HOME` | `agy acp --sandbox` | After `session/new`, mode is set to `plan`. Plan mode is not a hard write wall on every agy build. |

Page-sent `session/set_mode` or `session/set_config_option` that would leave the read-only mode is refused.

## Security model

- Listen on loopback only. The socket is not bound to `0.0.0.0` or `::`.
- Require an allowed browser origin and a one-time pairing token.
- Forward only the read and prepare tools listed above.
- Refuse submit, send, pay and sign as whole name tokens.
- Answer `session/request_permission` in the bridge. Auto-reject any kind other than `read`, `search`, `fetch` or `think`. Relay only `read` requests to the page. A page allow on execute or edit never reaches the agent.
- Refuse `fs/write_text_file` and every `terminal/*` method in both directions.
- Rewrite `initialize` so `fs.writeTextFile` is false and `terminal` is false.
- Keep no logs by default. `--debug` writes redacted metadata only: method names and sizes. Payloads, tokens and paths are not logged.

## Add a transport later

`AgentTransport` in `transport.ts` is the seam. Stdio ACP is the current implementation in `stdio-transport.ts`. A later Grok Build agent SDK transport, with the user bringing their own key, can implement the same interface and be passed into `startBridge` without changing the WebSocket or policy layers.

## Logging

No logs by default. `--debug` writes method names and sizes only.

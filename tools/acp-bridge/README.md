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
node tools/acp-bridge/dist/bridge.js --db ./state.db
```

## Run

Recommended agent: `kanithanj`. It has no shell or file tools, it is deny by default, and nothing submits.

```bash
kanithanj-acp-bridge --db ./state.db
```

Omitting `--agent` selects `kanithanj`. Build the binary with `cd engine && cargo build -p kanithanj-app --bin kanithanj-acp`, then put `engine/target/debug` on `PATH`. The bridge only looks up the command name `kanithanj-acp`. `--db` is passed through to `kanithanj-acp --db <path>`. If `--db` is omitted, `KANITHANJ_STATE_DB` is forwarded for this agent only. Prompts are slash commands: `/<operation> {json args}`.

`--agent` may also be `grok`, `claude` or `agy`. Those three refuse to start unless `--allow-coding-agent` is given. With that flag the bridge prints a one-time stderr warning that their own global auto-approve settings can bypass the bridge permission checks. The command table lives in `agents.ts` and ships compiled in `dist/agents.js`.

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

Forbidden names are matched as whole tokens split on `_`, `-`, `/`, `.` and camelCase. `submit`, `send`, `pay` and `sign` are refused. `design` and `assign` are not. Anything not on the allowlist is refused. For `kanithanj`, the slash operation must be on that same list.

## Agent spawn, env and mode

The agent starts in a fresh empty temp directory, removed on exit. `session/new` and `session/load` `cwd` are rewritten to that directory. The sandbox stays enforced. The page cannot turn it off.

The child env is `PATH`, `HOME`, plus only the keys listed here. Node may also set `PWD` from the temp cwd.

| Agent | Extra env | Start args | Read-only / plan mode |
| --- | --- | --- | --- |
| kanithanj | `KANITHANJ_STATE_DB` | `kanithanj-acp --db <path>` when `--db` is set | Deny by default. No shell or file tools. |
| grok | `XAI_API_KEY` | `grok agent stdio` | No client-toggleable ACP read-only mode. The bridge does not pass `--always-approve`. |
| claude | `ANTHROPIC_API_KEY`, `CLAUDE_CODE_EXECUTABLE` | `claude-agent-acp` | After `session/new`, mode is set to `plan`. |
| agy | none beyond `PATH` and `HOME` | `agy acp --sandbox` | After `session/new`, mode is set to `plan`. Plan mode is not a hard write wall on every agy build. |

Page-sent `session/set_mode` or `session/set_config_option` that would leave the read-only mode is refused.

## Security model

- Listen on loopback only. The socket is not bound to `0.0.0.0` or `::`.
- Require an allowed browser origin and a one-time pairing token.
- Forward only the read and prepare tools listed above.
- Refuse submit, send, pay and sign as whole name tokens.
- Default agent is `kanithanj`. `grok`, `claude` and `agy` need `--allow-coding-agent`. Their global config can auto-approve tools because `HOME` is passed through, so a tool may run without `session/request_permission`.
- Answer `session/request_permission` in the bridge. Auto-reject any kind other than `read`, `search`, `fetch` or `think`. Relay only `read` requests to the page. A page allow on execute or edit never reaches the agent.
- Watch agent `session/update` messages of type `tool_call` and `tool_call_update`. If the kind is `edit`, `delete`, `move` or `execute`, or any kind other than `read`, `search`, `fetch` or `think`, and the bridge has not already rejected a permission request for that `toolCallId`, kill the agent (`SIGTERM`, then `SIGKILL`), close the socket with code 1008 and reason `unapproved tool call`, do not forward that message, and record the lane and reason.
- Record a lane and reason for every permission decision in memory. Nothing is logged unless `--debug`, and then only redacted verdict, lane and reason.
- Keep the sandbox enforced. Disable attempts from the page, flags or env are ignored. A path outside the temp directory needs a labelled crossing.
- Refuse `fs/write_text_file` and every `terminal/*` method in both directions.
- Rewrite `initialize` so `fs.writeTextFile` is false and `terminal` is false.
- Keep no logs by default. `--debug` writes redacted metadata only: method names, sizes, and permission verdicts. Payloads, tokens and paths are not logged.

## Add a transport later

`AgentTransport` in `transport.ts` is the seam. Stdio ACP is the current implementation in `stdio-transport.ts`. A later Grok Build agent SDK transport, with the user bringing their own key, can implement the same interface and be passed into `startBridge` without changing the WebSocket or policy layers.

## Logging

No logs by default. `--debug` writes method names, sizes, and redacted permission decisions only.

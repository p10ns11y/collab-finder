# SI workflow

Design and product agents use this path to design a flow and to run prepare and apply through harnesses. The web UI stays as it is.

## Run Liturgy

1. Run `pnpm liturgy`.
   Why: The check compares each intended workflow with the live xstate graph.

2. Read `docs/liturgy/flow-intent.json`, `docs/liturgy/results-intent.json` and `docs/liturgy/direction-intent.json` before you change a machine.
   Why: Those files are the intended states, events, reachable states, and terminal states.

3. If the check reports drift, fix the machine or update the intent on purpose, then run `pnpm liturgy:snapshot`.
   Why: The snapshot records the graph that the last accepted intent produced.

4. Keep Liturgy in `pnpm run ci-check-light` and in the CI `check` job.
   Why: A pull request then fails when the graph and the intent no longer match.

## Attach a harness

The same stdio MCP server drives the web flow. It uses the existing xstate machines and the WebMCP tool names `find_roles`, `tailor_cv`, and `show_apply_pack`.

Start command, from the repo root:

```bash
node --experimental-strip-types --disable-warning=ExperimentalWarning apps/web/harness/si-mcp.ts
```

### grok

1. Add the server with project scope:

```bash
grok mcp add --scope project kanithanj-si-flow -- node --experimental-strip-types --disable-warning=ExperimentalWarning apps/web/harness/si-mcp.ts
```

   Why: grok then starts the server as a local stdio process.

2. Or keep this block in `.grok/config.toml`:

```toml
[mcp_servers.kanithanj-si-flow]
command = "node"
args = ["--experimental-strip-types", "--disable-warning=ExperimentalWarning", "apps/web/harness/si-mcp.ts"]
```

   Why: A committed project config lets grok attach the same entry on mac-mini, laptop-1, or laptop-2.

### claude

1. Keep this block in `.mcp.json`:

```json
{
  "mcpServers": {
    "kanithanj-si-flow": {
      "type": "stdio",
      "command": "node",
      "args": ["--experimental-strip-types", "--disable-warning=ExperimentalWarning", "apps/web/harness/si-mcp.ts"]
    }
  }
}
```

   Why: Claude Code reads project MCP servers from `.mcp.json`.

2. Or add it with:

```bash
claude mcp add --transport stdio --scope project kanithanj-si-flow -- node --experimental-strip-types --disable-warning=ExperimentalWarning apps/web/harness/si-mcp.ts
```

   Why: The CLI writes the same project entry.

### agy

1. Keep this block in `.agents/mcp_config.json`:

```json
{
  "mcpServers": {
    "kanithanj-si-flow": {
      "command": "node",
      "args": ["--experimental-strip-types", "--disable-warning=ExperimentalWarning", "apps/web/harness/si-mcp.ts"]
    }
  }
}
```

   Why: agy reads workspace MCP servers from that file.

2. Or add it with:

```bash
agy mcp add kanithanj-si-flow -- node --experimental-strip-types --disable-warning=ExperimentalWarning apps/web/harness/si-mcp.ts
```

   Why: The CLI registers the same stdio command.

## Prepare and apply

1. Call `start_flow`, then `read_flow_state`.
   Why: The state lists the next events the machine will take.

2. Call `find_roles`, then `tailor_cv` or `show_apply_pack`, and follow the advertised next events.
   Why: Prepare runs through the same machines and page tools as the web flow.

3. Call `read_prepared_output` to read the outline and the pack.
   Why: The prepared result stays local. The public build sends no visitor data.

4. Treat apply as irreversible. `show_apply_pack` with `apply` or `send` only opens confirm. `CONFIRM` without `approval` is refused. Dry-run is the default. Even after approval, `applied` and `sent` stay false.
   Why: A person must consent, and the public build never applies or sends.

5. If a private engine is absent, keep using the public pool.
   Why: The harness entry does not import, path, or read a private engine.

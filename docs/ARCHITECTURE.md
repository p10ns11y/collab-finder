# Architecture

Archify drew the current map from the live entries on `main`. The source is `docs/architecture.architecture.json`. The rendered diagram is `docs/architecture.html`.

A visitor opens the public site at `/`. `apps/web` loads the direction screen, fetches the public job pool, and matches in the browser with `packages/core`. Typed text stays in the tab. The service worker caches the shell and fetches pool files from the network first.

The hiring-study engine lives in `engine/`. The ACP bridge in `tools/acp-bridge` binds loopback, checks origin and a one-time token, and runs `kanithanj-acp`. The public page does not open that socket.

The desktop shell is `apps/desktop` with `src-tauri`. It keeps operator data on local disk. This cleanup leaves that shell frozen.

CI runs the desktop check, the web build and browser tests, the engine crate tests, and the liturgy snapshots for the direction machine.

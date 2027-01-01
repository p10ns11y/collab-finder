# kanithanj.ai

kanithanj.ai (formerly collab-finder): deterministic firm and warm-path facts for a downstream pick step.

Steering: [docs/STEERING.md](docs/STEERING.md)

The desktop frontend is in `apps/desktop`. The public site is `apps/web`. Shared matching code is in `packages/core`. The Rust/Tauri crate stays in `src-tauri`. The hiring-study engine crates `kanithanj-core`, `kanithanj-s1`, `kanithanj-eval`, `kanithanj-app`, and `kanithanj-cli` live in `engine/`.

Every merge to `main` builds `apps/web` on Vercel and deploys the public site at https://kanithanj-ai.vercel.app with the public job pool. The deployment build and the checks that can fail it are described in [apps/web/README.md#deployment](apps/web/README.md#deployment).

**Agents:** [AGENTS.md](AGENTS.md) · **Playbook:** [docs/agent-playbook.md](docs/agent-playbook.md) · **Guide:** [docs/GUIDE.md](docs/GUIDE.md)

---

## Quick start

**Needs:** Node LTS, pnpm, Rust stable, [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/) (Linux: GTK/WebKit).

```bash
pnpm install
pnpm tauri dev
```

Arch install to PATH:

```bash
pnpm install:local    # → ~/.local/bin/kanithanj.ai
```

---

## First run (3 steps)

| Step | Where | What |
|------|--------|------|
| 1 | **Settings** | X bearer + xAI API key |
| 2 | **Preferences** | Install **kanithanj.cv** (packs from app data; facts at `~/.config/kanithanj.cv/cvdata.json`) |
| 3 | **Discover** | Paste URL or JD → Evaluate → Prepare → Generate apply CV |

CV packet is built **locally** (textarea → checkout prune / installed cvdata → operator pack). xAI key is only needed for Evaluate and Prepare.

Apply CLI how-to: [vendor/kanithanj-cv/README.md](vendor/kanithanj-cv/README.md). Details: [docs/GUIDE.md](docs/GUIDE.md) · Config: [docs/config.md](docs/config.md) · Setup/troubleshooting: [docs/SETUP.md](docs/SETUP.md)

---

## Verify

```bash
pnpm run gate       # build + domain verify + cargo test --lib
```

See [docs/ci.md](docs/ci.md) for CI jobs.

---

## Docs

| | |
|--|--|
| [docs/GUIDE.md](docs/GUIDE.md) | Screens, hunt loop, architecture map |
| [vendor/kanithanj-cv/README.md](vendor/kanithanj-cv/README.md) | How to use the apply-CV CLI |
| [docs/SETUP.md](docs/SETUP.md) | Install, credentials, Arch notes |
| [docs/config.md](docs/config.md) | Rank packs + operator config |
| [docs/tauri-commands.md](docs/tauri-commands.md) | IPC / invoke reference |
| [docs/system-one-jev.md](docs/system-one-jev.md) | System One + Two hunt loop (Fit Reflex note) |
| [docs/release.md](docs/release.md) | Tag → GitHub Release binary |
| [engine/README.md](engine/README.md) | Engine crates `core`, `s1`, `eval`, `app`, and `cli`: what they do, and how to build and test |

Private tool for p10ns11y.

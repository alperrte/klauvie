# Development Workflow — Klauvie

> Status: agreed collaboration model; refined as the first compatibility tests are completed.

## Roles

| Role | Responsibility |
|---|---|
| Product owner | Scope, acceptance criteria, review, testing decisions, final approval |
| ChatGPT | Architecture discussion, Rust explanations, planning and independent review |
| Claude Opus 5.5 High | UI/UX, design system, desktop screen and mascot design |
| Codex / Claude | Bounded implementation tasks, tests, documentation and refactoring |

No model acts as an autonomous release manager. The owner approves external writes, commits, pushes and releases.

## Working loop

1. **Understand:** Read `docs/DECISIONS.md` and existing relevant source. State requirements and unknowns.
2. **Scope:** Identify a small change, affected modules, tests and observable acceptance criteria.
3. **Teach:** Explain relevant Rust concepts in plain language (e.g. `enum`, `Option`, `Result`, ownership, traits).
4. **Implement:** Make only the approved changes. Avoid unrelated refactoring.
5. **Verify:** Run tests, lint and formatting; report verified outputs and known limits.
6. **Review:** Show a diff summary, tradeoffs, and any open decisions. Obtain explicit approval before commit/push.

Branches and pull requests (owner's rule, 2026-12-23):

- Every independent development stage gets its own branch and its own PR.
- Each logical change is a local commit of its own, once the owner has approved the commits of that stage.
- Avoid piling up large PRs. When a stage grows clearly past its plan, say so and propose a split.
- Nothing is merged before CI has passed and the review is finished. Push, PR and merge each need the owner's approval.

## Phased roadmap (high level)

1. Repository foundation and development policies.
2. Rust toolchain onboarding and small event compatibility probe.
3. Rust domain/session model with state-machine tests.
4. Provider adapters, safe hook integration and restricted local IPC.
5. SQLite persistence and data retention controls.
6. Tauri dashboard, system tray and notification manager.
7. Claude Opus visual design integration, mascot animation and accessibility.
8. Windows compatibility, packaging, GitHub Releases and later SignPath Foundation assessment.
9. Later: website and additional platforms. (The optional VS Code bridge came with KL-014G.3.)

## Compatibility gate

Test each of these independently on Windows: Claude CLI, Claude VS Code panel, Codex CLI, Codex VS Code panel. For each, record application/provider versions, session discovery, attention/permission events, turn end, rate limits, and ability to focus the correct window. Do not represent untested cases as working.

## Design handoff

An approved design handoff should include component states, Warm Dark tokens (no light theme in the first release), scaling, keyboard accessibility, reduced motion, popup behavior and CPU-conscious animations. Implementers should not replace the design without review.

## Release discipline

The first public version is **v0.1.0** only after there is a usable, tested Windows build. Each later release should have a changelog, test evidence and an explicit release approval. There is no promise of a fixed release cadence.


## Build features (KL-014G.2)

The normal executable has no default features. Three compile-time features exist and all are off in normal builds and distribution:

- `panel-validation`: a temporary live-validation feature with its own data directory (see AGENTS.md).
- `isolated-tests` (`klauvie-ipc`): gives tests their own `.test` pipe and credential scope, so a test run never binds or deletes the production IPC objects of a running Klauvie. It is enabled only as a dev-dependency of `klauvie-hook`, and a release build that enables it fails with `compile_error!`.

- `personal-claude-limits` (`klauvie-desktop`, KL-017): lets Klauvie ask the user's own Claude account for its plan limits. It is for a build somebody makes for their own use (`npm run build:personal`). It changes no data directory and no approval; the build script refuses it together with a release channel (DECISIONS §11).

After building with `npm run tauri build -- --no-bundle`, run `cargo tree -e features` to confirm that none of them is active.

## VS Code bridge (KL-014G.3)

`apps/vscode-bridge` is a small VS Code extension, separate from the desktop package. From that folder:

- `npm ci`, then `npm run typecheck`, `npm test` and `npm run build`.
- `npm run package -- ../../target/release` writes `klauvie-bridge-<version>.vsix` beside the development executable. Klauvie installs it from there after the user's consent (first setup, step 4). Without a folder the package goes to `dist/`.
- Open VS Code windows pick it up after a reload.

The extension has no dependencies (KL-017C): it asks the installed Claude Code for its running sessions with the documented `claude agents --json`. The package holds only Klauvie's own code under the MIT licence. Its version is its own; `BRIDGE_VERSION` in `klauvie-integrations` names the version Klauvie installs and has to change with it.

## Windows installer (KL-018A)

`npm run installer -- prerelease` (or `stable`) from `apps/desktop` builds the forwarder with a static C runtime, the bridge package and the NSIS installer, and writes a SHA-256 file next to it. The result is in `target/release/bundle/nsis`. The version must be the same in `package.json`, `tauri.conf.json` and the desktop `Cargo.toml`, and must fit the channel.

- `tauri.installer.conf.json` turns bundling on for this command only. `npm run tauri build -- --no-bundle` stays the way to build the development executable.
- `installer/hooks.nsh` holds Klauvie's additions to Tauri's template, `English.nsh` and `Turkish.nsh` the texts. The two text files must have no byte order mark, because Tauri adds one; `hooks.nsh` needs one.
- Try an installer only with a separate product name, identifier and data folder. It would otherwise replace the owner's own Klauvie.

## Distribution check

`npm run check:dist` fails by design when the local ElevenLabs recordings in `src/assets/vie/voice-local/` (gitignored, licence for distribution not confirmed) are present. To produce a clean candidate build without touching them, export the commit with `git archive` into a separate folder (ignored files are left out), provide `node_modules` there, build and run the check (expected result: `check-dist: ok`). Recordings are never committed or shipped. How the set is built from the owner's files, and what has to be confirmed before it may ship: [AUDIO.md](../assets/vie/audio/AUDIO.md).

## Third-party notices (KL-014G.3)

`THIRD_PARTY_NOTICES.txt` at the repository root lists every third-party package that ships in Klauvie and reproduces each distinct licence text once. `npm run notices` (from `apps/desktop`) generates it offline from the installed npm production dependencies and from `cargo metadata` for the normal dependencies of `klauvie-desktop` and `klauvie-hook` on `x86_64-pc-windows-msvc`. The bundle ships it with `LICENSE` through `bundle.resources` in `tauri.conf.json`.

Before a release candidate, and whenever `package-lock.json` or `Cargo.lock` changes, run `npm run check:notices`; it fails when the file is stale. It is not a CI step because the front-end CI job has no Rust toolchain.

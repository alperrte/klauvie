# AGENTS.md — Klauvie Development Rules

Read [docs/DECISIONS.md](docs/DECISIONS.md) and [docs/DEVELOPMENT_WORKFLOW.md](docs/DEVELOPMENT_WORKFLOW.md) **before** changing code. When documents conflict, stop and explain the conflict; do not silently guess.

## Product boundaries

- Klauvie is a **local-first, Windows-first desktop application** that monitors supported Claude Code and Codex sessions.
- Core architecture: **Rust modular monolith**, Tauri 2 desktop UI, React/TypeScript front end, SQLite local persistence.
- Keep portable domain logic independent of Tauri, Windows APIs, provider-specific payloads and the database.
- A VS Code extension is optional, not a prerequisite for basic monitoring.
- No server, cloud account, database daemon or background Windows Service in the initial architecture unless the owner explicitly approves a change.
- Do **not** claim all providers and panels are supported without reproducible compatibility evidence.

## Safety and privacy

- NEVER auto-approve permissions or send messages/commands into existing Claude/Codex sessions without a separately approved design and verified integration.
- Hook setup/change/remove requires user consent; preserve and restore existing settings and other users' hooks. Klauvie must fail safely when its app is offline.
- No prompt/source-code/terminal-output collection by default. No telemetry by default. Retain only approved metadata; respect 7/30 day retention.
- Treat hook events, file content, workspace paths and other external inputs as untrusted. Validate them and avoid logging secrets.
- Keep the hook forwarder short-lived and use restricted local IPC.

## Engineering standards

- Keep changes small and scoped to the current approved task; avoid speculative features, premature abstraction, or unnecessary dependencies.
- Write tests for state transitions, event normalization, deduplication, security boundaries and retention as the respective features are added.
- Run relevant formatter/linter/tests and report the **actual commands and results**; if they cannot run, say why.
- For errors use explicit typed handling rather than hiding failures. Do not introduce `unsafe` Rust without a documented justification and approval.
- Protect Windows-specific code behind explicit platform interfaces, leaving room for Linux/macOS later.
- Document breaking changes and update decision/architecture docs when an approved architectural decision changes.

## Internationalization — mandatory

- Every user-visible feature supports **Turkish and English** from its first version: labels, tooltips, errors, empty states, notifications, tray/menu texts and accessible names all go through the i18n catalogs in `apps/desktop/src/i18n` (`en.ts` is the source of truth; `tr.ts` must have the same keys and placeholders). No hard-coded user-visible strings in components.
- Dates, times, relative times, numbers and plurals use the selected language (`Intl`), never hand-built fragments.
- Provider-originated content (prompts, tool names, paths, ids) is shown as received and is not translated. Backend status enums, IPC contracts and technical details are not translated.
- A feature without both languages, or with a failing key-equality test, is not done. Check new English text for overflow at the supported window sizes.
- Vie's English copy is written naturally, not translated word for word, and keeps the same facts and the same status rules in both languages.

## Educational development

The project owner is **learning Rust**. Before implementing a task, explain its purpose, affected files, and the Rust concept involved. Afterward, summarize what changed and how to validate it. Prefer small commits and reviewable diffs over one-shot implementation.

## Executable and validation mode - mandatory

- There is exactly **one** development executable: `target\release\klauvie-desktop.exe`. Never create or keep a second app: no `*-validation.exe`, renamed or copied exes, temporary VS Code/Codex environments or alternative apps.
- Build it only with `npm run tauri build -- --no-bundle` from `apps/desktop` (plain `cargo build --release` does not embed the frontend). Afterwards run `git checkout -- apps/desktop/src-tauri/permissions`.
- Unverified capabilities stay closed in `klauvie-integrations::contract`. A live test of one may use only an explicit, temporary compile-time feature that is **off** in normal builds, CI and distribution, is never a default feature or a runtime switch, and is removed after the test. It must use its own data directory so test trust records never mix with production trust records, production data or user settings. Stored approvals are never widened automatically.
- After every build, verify and report which features are active. A normal build contains no validation feature or validation data directory.
- If a build needs the running app closed (the exe is locked), tell the owner and wait. Closing or restarting the running app is allowed only with the owner's explicit approval for that occasion. Never touch any other process or the owner's open sessions.

## Design and AI assistant responsibilities

- Claude Opus 5.5 High owns **UI/UX, design system, mascot and animation design direction**; implementation can be assigned to Codex or Claude.
- The implementation agent must follow approved design artifacts, not silently invent a competing design.
- A design agent must not silently revise domain contracts or core architecture.
- Coordinate changes through documented proposals and the owner's review.

## Source control — mandatory

- **DO NOT commit, push, merge, create tags, publish releases, or modify remote GitHub state without explicit approval from the owner.**
- Do not add AI `Co-authored-by` or similar trailers to commits.
- Before requesting approval, show changed files, expected behavior, tests and intended commit scope.
- Do not modify unrelated repositories or global provider configurations without permission.

## Current engineering focus

KL-015 first setup, one stage at a time. KL-015A (foundation and detection) and KL-015B (the guided screens) are implemented, KL-015C (setup from the app) and KL-015D (Settings and Integrations) are implemented too, and KL-015E (acceptance) was run with synthetic events. The owner's review is next; new work needs its own approved plan. Follow [docs/ONBOARDING.md](docs/ONBOARDING.md), [docs/DESKTOP.md](docs/DESKTOP.md) and the current step in [docs/DECISIONS.md](docs/DECISIONS.md) §11. Work one approved task at a time. Do **not** build screens whose design has not been approved.

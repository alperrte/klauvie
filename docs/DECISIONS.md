# Klauvie — Product Decision Record

> **Project:** Klauvie Desktop  
> **Document:** `DECISIONS.md` (initial project decision record)  
> **Version:** 0.2  
> **Last reviewed:** 2026-12-06  
> **Status:** Product decisions recorded; technical capabilities subject to compatibility tests  
> **Next action:** the owner's review of KL-015, first setup (see [ONBOARDING.md](ONBOARDING.md)); open work is in [BACKLOG.md](BACKLOG.md).

## 1. Product vision

**Klauvie** is an open-source, lightweight, local-first Windows desktop companion for developers running multiple **Claude Code** and **Codex** sessions across VS Code chat panels and terminal sessions.

**Core promise:** The developer should not have to constantly switch among VS Code windows to discover which AI agent needs attention. Klauvie observes supported agent events, identifies the associated project and session when possible, and alerts the developer without taking control of the agent's workflow.

### Product principles — APPROVED

1. **Desktop-first:** The standalone application must be useful without a Klauvie VS Code extension.
2. **Extension-optional:** The local VS Code bridge (`apps/vscode-bridge`, KL-014G.3) adds Go to session and Claude chat titles. Monitoring works without it.
3. **Local-first and privacy-first:** Normal use does not require a hosted service or cloud database.
4. **Low overhead:** Event-driven observation, minimal idle CPU/RAM, no screen scraping or frequent whole-file polling as a default strategy.
5. **Observer-first:** Klauvie does not automatically reply, approve permissions, edit code, or control other agents in v0.1.0.
6. **Modular monolith:** Separate responsibilities in one cohesive Rust/Tauri application rather than microservices.
7. **Windows-first, cross-platform-minded:** Windows 10/11 first; Linux and macOS planned, without contaminating the portable core with Windows-only implementations.
8. **Learn while building:** Work should be broken into small, explained, testable Rust changes; no blind vibe-coding.

## 2. Decision register

Statuses: **APPROVED** = user decision; **RECOMMENDED** = engineering default, to validate; **RESEARCH** = desired feature with unproven integration; **DEFERRED** = not part of v0.1.0.

| ID | Decision | Status | Notes |
|---|---|---|---|
| DEC-001 | Primary product is Klauvie Desktop. | APPROVED | Standalone Windows app. |
| DEC-002 | Hybrid interface: system tray + right-edge notification + full dashboard. | APPROVED | The dashboard is not required to stay visible. |
| DEC-003 | Closing the dashboard hides it to the system tray. | APPROVED | Right-click tray icon → **Exit** quits the application. |
| DEC-004 | Alerts when Claude/Codex asks a question or needs user attention/approval. | APPROVED | Display precise state only if a trustworthy event exists. |
| DEC-005 | Alert when an agent finishes responding/working. | APPROVED | `Stop` is *not proof of successful task completion*. Prefer 'Ready to review' if success is unverified. |
| DEC-006 | Alert when usage/rate limit is reached. | APPROVED / RESEARCH | Capability is adapter-specific; see §5. |
| DEC-007 | Session history retention choices: 7 days or 30 days. | APPROVED | User-selectable; retention cleanup required. |
| DEC-008 | Automatically install hooks *with explicit consent*. | APPROVED | Preserve other hooks; reversible setup/uninstall. |
| DEC-009 | Klauvie has a cute, animated mascot as its notification guide. | APPROVED | Mascot pulls the notification panel in from the right. |
| DEC-010 | Mascot greets with 'Hey!' and a sound effect. | APPROVED | Sound controls and accessibility safeguards required. |
| DEC-011 | Release first usable version, then make regular GitHub releases as features land. | APPROVED | Semantic versioning and changelog. |
| DEC-012 | Architecture is a modular monolith. | APPROVED | Core separate from presentation and platform adapters. |
| DEC-013 | Rust + Tauri 2 for desktop, React/TypeScript for UI. | APPROVED | 2026-12-06: Vite, Tailwind v4 and npm approved. No state, router or headless UI library. Warm Dark only; no light theme in the first release. See [DESKTOP.md](DESKTOP.md). |
| DEC-014 | Use SQLite rather than PostgreSQL on desktop. | APPROVED | No DB server; portable and local. |
| DEC-015 | Make VS Code extension optional. | APPROVED | Advanced IDE targeting can be a later release. |
| DEC-016 | MIT open-source license for the code. Vie, the companions, the logo, the pictures and the voice are under a separate asset licence. | CHANGED 2026-12-26 (KL-018.1) | The owner does not want Vie used in other products. Copies already published under MIT keep that licence. See [ASSET_LICENSES.md](../ASSET_LICENSES.md). |
| DEC-017 | SignPath Foundation signing after usable Windows release. | APPROVED GOAL | Application eligibility/approval not guaranteed. |
| DEC-018 | Direct reply from Klauvie alongside 'Go to session'. | RESEARCH / DEFERRED | Desired UX; **not a v0.1.0 capability**. See §6. |
| DEC-019 | Initial distribution: GitHub Releases with Windows installer. | APPROVED | VS Code Marketplace and later platforms are separate milestones. |
| DEC-020 | No commits or pushes without user approval. | APPROVED WORKFLOW | Show what changed and why before source-control actions. |
| DEC-021 | A Tauri-free `klauvie-app` crate owns DTOs, the RuntimeService actor and command logic; `klauvie-desktop` is a thin Tauri shell outside the default workspace members. | APPROVED 2026-12-06 | Bounded queue, timeouts, shutdown order and 64-bit-as-string rules in [DESKTOP.md](DESKTOP.md). |
| DEC-022 | Desktop security baseline: strict production CSP, per-command capabilities for the main window only, no opener/shell/fs/http/dialog permission in the frontend. | APPROVED 2026-12-06 | **Open folder** opens a validated local workspace directory in Explorer from the backend on a user action only. Network paths are refused. |
| DEC-023 | Connection health, capability contract level and user trust (`PanelTrust`) are independent. User trust never makes a capability VERIFIED. | APPROVED 2026-12-06 | Only contract-allowed and user-selected capabilities change state or notify. Trust is stored in SQLite (migration 004) and can be revoked. No hook file changes in the trust flow. Claude VS Code `Write`, `PermissionRequest` and `AskUserQuestion` enter the contract only after the live panel validation in T2b.1; until then they stay `ObservedOnly`. |
| DEC-024 | Sessions that need attention or are ready to review are never hidden by paging; counters show real totals. | APPROVED 2026-12-06 | Separate `dashboard_overview` read; other sessions page by 50 up to 200. |
| DEC-025 | A session's workspace (and so its project name and "Open folder" target) is the **first valid `cwd` the session reported**; later `cwd` values (`cd`) never replace it. | IMPLEMENTED 2026-12-17 (KL-014G, accepted 2026-12-23) | Hook `cwd` follows the agent. Claude's `CLAUDE_PROJECT_DIR` is documented as the directory the session started in (not a project root) and Codex hooks have no root field, so no provider-verified project root exists; none is guessed (no git, no parent-folder walk, no manifest/folder-name heuristics). A session launched in a subfolder keeps that subfolder; a session first seen after a `cd` keeps the folder it was first seen in. Rule lives in one place (`SessionStateMachine::observe_with_evidence`) so a verified root can later be ranked above it. |
| DEC-026 | Klauvie asks GitHub which versions are published: when the user presses the button, and by itself at most once in 24 hours. The user can switch the automatic check off. | CHANGED 2026-12-25 (KL-018B; button only since 2026-12-24) | A check only compares version numbers. It runs the `curl.exe` that ships with Windows with a fixed address and headers; nothing about the user or this copy is sent. An automatic check that fails says nothing. |
| DEC-027 | Updates are installed by Tauri's official updater plugin from signed NSIS packages on GitHub Releases. Downloading and installing each need the user's own click; Klauvie never closes by itself for an update. | APPROVED 2026-12-25 (KL-018B) | Signature and signed version are mandatory, no downgrade. Only Klauvie's own release addresses are accepted. The front end has no updater permission. A build without a public key checks for versions but installs nothing; the owner creates the production key. See [UPDATES.md](UPDATES.md). |
| DEC-028 | The first beta has no Authenticode signature. | APPROVED 2026-12-25 (KL-018) | Windows may warn before the installer runs; the documentation says so. The goal of DEC-017 stays. |
| DEC-029 | Vie's recordings are in the published installer, not in the repository. Builds from the public source are silent. | APPROVED 2026-12-25 (KL-017) | `npm run installer` takes them only from a folder named on the command line and only by their SHA-256. CI never has them, so the published installer is built on the owner's computer. |

## 3. First-release scope: v0.1.0

### Must-have product capabilities (P0)

- Launch a standalone Windows app with a system tray icon and a full dashboard.
- Hide the dashboard on close; **Exit** in the tray menu actually terminates Klauvie.
- Detect installed/supported Claude Code and Codex installations and allow the user to configure their hook connections.
- Observe session and agent events on supported CLI and VS Code panel configurations, **only where verified by compatibility tests**.
- Distinguish simultaneous sessions from the same provider and project by provider/session identity; do not merge them solely because they share a folder.
- Show session/project identity, source, last observed event and confidence in current state.
- Display attention-required, review-ready and supported limit/error notifications.
- Show a mascot-driven notification with the planned right-edge entrance animation and optional 'Hey!' audio cue.
- Support notifications leading to **Open session/project** with safe fallback when exact session targeting is unavailable.
- Provide a notification history and session metadata history with a user-selected **7 or 30 day** retention policy.
- Provide integrations/settings pages including connection test, repair/uninstall, sound on/off, notification preferences and history retention.
- Function without the VS Code extension; report degraded targeting capabilities transparently.
- Never block or break an agent when Klauvie is shut down, disconnected or encounters malformed data.

### Not included in v0.1.0 (explicitly deferred)

- Answering questions directly from Klauvie or submitting messages into existing third-party chat panels.
- Auto-approving tool permissions, auto-responding to conversations or manipulating agent workflows.
- Guaranteeing direct focus on an existing VS Code chat **thread** (rather than opening the correct project/window as available).
- Full-screen terminal mirroring, PTY takeover, AI analysis of prompts, or full transcript collection by default.
- Cloud sync, accounts, telemetry by default, Linux/macOS installers or other agent integrations.

## 4. Hybrid desktop interaction decisions

### Tray / window lifecycle — APPROVED

- On startup, Klauvie initializes the core and tray. Whether the dashboard opens automatically is a **RECOMMENDED** onboarding setting, not yet a final decision.
- The dashboard's X control **hides to tray** rather than terminating the monitoring process.
- Tray left-click opens/focuses the dashboard (**RECOMMENDED**); right-click offers **Open Klauvie**, **Pause notifications** (recommended), and **Exit** (approved). KL-007 ships **Open Klauvie** and **Exit** only. **Pause notifications** waits for backend support.
- Exiting stops Klauvie only; it must not stop Claude Code, Codex or VS Code.
- On relaunch, stale persisted session states must not be presented as definitely live without revalidation.

### Notification policy — APPROVED

Notify when:

1. **Question / needs input:** A reliably identified agent or interactive workflow asks for user response.
2. **Permission / user action required:** A tool permission or other supported user-attention request is pending.
3. **Response / turn ended:** The agent has produced its last response; wording is **'Ready to review'** unless successful task completion is proven.
4. **Usage or rate limit reached:** A trustworthy provider-specific limit/error signal arrives.

Do **not** notify for every tool call, file read, token or intermediate progress message. Raw events may still appear in an optional lightweight activity timeline.

Her önemli bildirim ayrı korunur ve kullanıcı kapatana kadar görünür kalabilir. Okunmamış bildirim merkezinde erişilebilir kalır. P1 kullanıcı müdahalesi olayları, P2 yanıt tamamlanması olaylarından önce gelir. Aktivite sessizce izlenir. Tekrar ayıklamak için aynı güvenilir olay veya istek kimliği gerekir. Okunma ve kapatma işlemleri agent durumunu değiştirmez. Pencere ve bildirim merkezi sonraki UI aşamasında tasarlanır.

### Mascot and notification experience — APPROVED direction

- Klauvie will have a friendly, cute mascot that acts as a **notification guide**, not merely a static logo.
- On an important event, the mascot appears at the right screen edge and **pulls the notification panel onto the screen with its hand**.
- The greeting is visually friendly (e.g. 'Hey!') with a short configurable **sound effect**.
- The mascot must never cover the developer's work unnecessarily or steal keyboard focus.
- UI movement should be brief and efficient; respect reduced-motion and mute preferences.
- Fullscreen apps, focus assist, multiple monitors, display scaling and accessibility will be tested.
- **APPROVED (2026-12-06, local design documents):** mascot name **Vie**, character concept and the Warm Dark colour system.
- **OPEN DESIGN:** Final Vie artwork, animation asset format, durations and sound identity. **Changed 2026-12-25 (KL-017):** the provisional Vie crops are gone; the clover, the provider marks and the app icons are Klauvie's own drawings and await the owner's final approval.

### Retention and privacy — APPROVED

- History retention options: **7 days / 30 days**. **RECOMMENDED default:** 7 days.
- A separate ability to clear data or disable optional history collection is recommended.
- Store session identity, project, event type, timestamps, connection state and notification read state.
- Do **not** store complete prompts, messages, source code, secrets, environment variables or terminal output by default.
- Cleanup must be automatic, and user-triggered clear must remove records from the local database as intended.
- SQLite migrations and a documented local storage location are mandatory.

## 5. Integration truthfulness and edge cases

### Claude Code

- Useful official hooks include `SessionStart`, `PermissionRequest`, `Notification`, `Stop`, `StopFailure`, and `SessionEnd`.
- `StopFailure` can indicate `error: rate_limit`; this supports reliable **rate-limit error detection**, but **does not by itself identify which allowance ended, remaining usage, or reset time**.
- Some asynchronous/background tool and subagent events can look like completion/failure of the main user task. Correlate events with the correct turn/session before alerting.

### Codex

- Codex hooks can report tool permission and turn completion events, but actual IDE extension coverage must be confirmed against installed versions.
- Do **not** promise to know every kind of exhausted plan quota. Distinguish 'rate-limit/error reported' from verified 'quota exhausted'.
- Codex App Server has client-controlled thread/turn APIs; this does **not** automatically grant Klauvie access to control another already-open VS Code Codex extension session.

### Compatibility tests required BEFORE claiming full support

| Configuration | Session detection | Permission/input | Turn ended | Limit | Focus routing |
|---|---|---|---|---|---|
| Claude Code CLI in VS Code | To test | To test | To test | To test | To test |
| Claude Code VS Code chat panel | To test | To test | To test | To test | To test |
| Codex CLI in VS Code | To test | To test | To test | To test | To test |
| Codex VS Code chat panel | To test | To test | To test | To test | To test |

Record tested operating system, provider version, IDE extension version, sample hook payloads (with secrets redacted), successful/limited/unsupported behavior and reproducible test cases.

If a signal is not available, Klauvie must show **unknown/unsupported**, not invent a status or simulate an event.

## 6. Can the user answer from Klauvie?

**Desired future interaction:** On an incoming question, offer **Go to session** and **Reply from Klauvie**.

**Decision:** Keep **Go to session** as the usable v0.1.0 action. Mark **Reply from Klauvie** as a technical research track for v0.2.0 or later, **not shipped or enabled** until provider/session-specific control is verified.

Why this is difficult:

- Hooks are observation/event points and optional decision points; they are **not** a universal API for sending ordinary chat messages back into arbitrary open VS Code agent panels.
- Provider-controlled runtimes (e.g. Codex App Server, Claude Agent SDK) can support interactive input **for sessions they actually own/control**; this is not proof we can attach to another extension's existing conversation.
- Blind keyboard automation, clipboard injection and optimistic message forwarding are not acceptable implementations.

**Research spike acceptance criteria:**

1. Identify a documented, permitted input mechanism for each provider/source combination.
2. Prove that the outgoing reply is delivered to the **exact intended session**, not merely the correct project.
3. Show the original question, session and destination clearly before sending.
4. Require an explicit user action; do not use auto-approval or auto-send.
5. Ensure retries cannot cause duplicate sends, and report errors transparently.
6. Preserve minimum necessary content in memory; no full transcript storage as a side effect.

Permission approvals are **not** ordinary text replies. Keep them out of scope unless a separately reviewed, explicit secure approval flow is designed in the future.

## 7. Modular-monolith architecture boundaries

```text
klauvie/
├── apps/
│   └── desktop/                  # planned (KL-007): React/TypeScript UI
│       └── src-tauri/            # klauvie-desktop: thin Tauri 2 shell, tray, commands
├── crates/
│   ├── klauvie-domain/           # pure session/event/state types
│   ├── klauvie-core/             # session registry, state machine, notification policy
│   ├── klauvie-adapters/         # Claude and Codex payload normalization
│   ├── klauvie-integrations/     # hook plans, health checks, receiver, RuntimeHost
│   ├── klauvie-ipc/              # authenticated local transport
│   ├── klauvie-storage/          # SQLite repository, migrations, retention, backups
│   └── klauvie-app/              # planned (KL-007): Tauri-free DTOs, runtime actor, trust store
├── binaries/
│   └── klauvie-hook/             # small event-forwarder executable
├── spikes/
│   └── agent-compatibility/      # KL-002 compatibility probe (separate workspace)
├── docs/                         # decisions plus IPC, storage, hook, compatibility, desktop, CI
└── .github/workflows/            # CI; release pipeline later
```

Notification policy and dedupe live in `klauvie-core` and `klauvie-storage`. Platform-specific code stays behind traits inside the crate that needs it (for example the Windows IPC transport and the planned `FolderOpener`). A separate platform crate is created only when a second platform needs it.

**Boundary rules:**

- Domain logic must not directly depend on Tauri/React/Windows APIs.
- Platform-specific window focus and notifications live behind interfaces/traits.
- Provider-specific payloads are translated into typed, normalized events.
- The UI calls the Rust core; it does not directly manipulate SQLite or hook configuration files.
- Prefer one persistent desktop/core process plus a very short-lived hook sender; **no separate Windows Service** in the first version.
- Hook execution must be bounded, non-blocking where supported and fail safely without interrupting providers.
- Restrict local IPC to authorized user context and validate size/schema before parsing.

## 8. Quality and safety requirements

- No automatic approvals, command execution or direct changes to AI agent workflows by Klauvie.
- Hook installer asks permission, preserves existing user settings, backs up changes and supports precise rollback/uninstall.
- Offline functionality is the default. No remote data transmission, analytics or telemetry by default. The only requests Klauvie itself makes are the version check and a download the user asked for, both to GitHub (DEC-026, DEC-027).
- Display only provider-verified states; track unknown/stale states explicitly.
- Protect against malformed event payloads, duplicate events, stale sessions, process restarts and multiple VS Code windows.
- Avoid high-frequency global filesystem scans, screen polling and unnecessary CPU-heavy animations.
- Measure idle CPU, RAM, event-to-notification latency and disk writes on actual Windows systems; numerical targets must be **measured**, not claimed as achieved.
- Automated tests should cover event normalization, state transitions, dedupe, retention, IPC authorization and reinstall/uninstall behavior.

## 9. Release policy

### Version plan — APPROVED direction

- **v0.1.0:** First **usable** Windows release; system tray + essential monitoring and mascot notifications on verified environments.
- **v0.1.x:** Bug fixes, reliability improvements and compatibility updates.
- **v0.2.0+ (candidate):** Additional features such as enhanced window targeting and, only if proven safe, direct reply to supported owned sessions.
- **v1.0.0:** Later stability milestone with documented compatibility, polished onboarding and mature support.

For each public version:

- Git tag and GitHub Release.
- Human-readable `CHANGELOG.md`, migration/release notes as applicable.
- Build/test CI checks and downloadable Windows package.
- Any imposition of code-signing, updater or installer trust restrictions is documented.
- SignPath Foundation is a **target after eligibility**, not an entitlement or prerequisite to a local development build.

## 10. Collaborative Rust learning agreement

**User is new to Rust and wants to understand the engineering rather than merely paste generated code.**

For each implementation step:

1. Explain **why** the module exists and which requirement it meets.
2. Introduce the relevant Rust concept (ownership/borrowing, enums, traits, `Result`, async, threads, etc.) only when needed.
3. Write a small implementation, preferably with a unit/integration test.
4. Run and interpret the tests, including compiler errors and trade-offs.
5. Review the change together; do **not** silently implement unrelated modules.
6. Ask for approval before commits and pushes; show the intended change scope.

**Recommended learning milestones:**

- L0 — Rust toolchain, `cargo`, project structure, first executable and test.
- L1 — Structured event model using `struct`, `enum`, `serde`, `Result`.
- L2 — Session state machine and unit tests.
- L3 — Agent hook listener and local IPC.
- L4 — SQLite repositories and migrations.
- L5 — Tauri commands, tray and dashboard integration.
- L6 — Notification queue, mascot overlay, Windows installer and release CI.

## 11. Next steps in the agreed order

Done: repository bootstrap and CI; KL-002 compatibility probe; KL-003 domain and state machine; KL-004 adapters, hook management and Windows IPC; KL-005 SQLite persistence, retention and runtime (live `Stop` verified on Claude Code and Codex VS Code panels).

1. **KL-007 desktop foundation** (current): `klauvie-app`, dashboard overview read, live provider capability validation on real VS Code panels (T2b.1), PanelTrust backend, Tauri shell and CI, design tokens and shared components, production Dashboard with real runtime data, minimal trust approval UI, verification. See [DESKTOP.md](DESKTOP.md).
2. **KL-006b notification centre and popup design**, then implementation. Design comes first, one screen at a time. The notification centre screen is implemented as KL-011 (history, filters, search, bulk read/dismiss/delete with confirmation; see [DESKTOP.md](DESKTOP.md), [IPC.md](IPC.md) and [STORAGE.md](STORAGE.md)). Delete is a permanent, cascading delete independent of read and dismissed; history-wide actions say their scope. The desktop popup is implemented as KL-012 (verified P1 questions/permissions and P2 ReadyToReview only; no raw provider content in the popup; a separate minimal `popup` capability; the window is created on demand and destroyed afterwards; never takes focus; opening routes to the real notification and marks nothing; see [DESKTOP.md](DESKTOP.md) and [IPC.md](IPC.md)). The mascot overlay remains open.
3. Integrations screen: hook setup and repair with explicit consent are implemented (KL-014G.3, two-step plan and confirm); removal from the app remains open ([HOOK_MANAGEMENT.md](HOOK_MANAGEMENT.md)).
4. Remaining live verification: CLI surfaces and any panel capability that T2b.1 could not verify.
5. Build and release an honest, usable Windows v0.1.0; ship improvements as tagged GitHub releases.

**APPROVED (2026-12-15, KL-014G.1):** one narrowly scoped `unsafe` exception in `klauvie-desktop`. The crate stays `#![deny(unsafe_code)]`; only the Windows-only `native` module in `src-tauri/src/region.rs` may use it, to give the transparent popup window a native region (`SetWindowRgn`) so clicks outside the panel and Vie reach the application below. Every block carries a `SAFETY:` note, region handles are owned and freed by a `Drop` guard, errors are typed (`RegionError`) and no dependency was added. Any further `unsafe` needs its own approval. Details: [DESKTOP.md](DESKTOP.md).

**APPROVED (2026-12-26, issue #61):** the same `native` module may also subclass the popup window (`SetWindowSubclass`, `RemoveWindowSubclass`, `DefSubclassProc`), only to keep Windows from painting its classic title bar onto it (`WM_NCPAINT`, `WM_NCACTIVATE`). It holds no data, reads no pointer and adds no dependency. Any further `unsafe` still needs its own approval.

**ACCEPTED (2026-12-23; implemented 2026-12-17, KL-014G.2):**
- **Sessions:**
  - Provider-reported in-flight subagents keep a session busy.
  - The project is the first working folder.
  - Sessions have per-project numbers and user names (migrations 007 and 008).
  - Sessions are grouped by project, with a separate history screen.
  - Hide and forget are separate actions.
- **Notification centre:**
  - The tabs are New and Earlier; Earlier means read or dismissed.
  - Opening a session's drawer auto-reads its notes.
  - The centre width can be resized.
- **Settings:** Settings is its own screen. Language and 7/30-day history retention moved there.
- **Vie motion:**
  - Vie follows the cursor in stages; the pointer is never stored.
  - Per-kind idle clocks; random glance is removed.
  - Egg cadence is 60–120 s; E03 is preview-only.
- **Not shipped:**
  - Go to session was not shipped in KL-014G.2 because of the wrong-chat risk. It was added in KL-014G.3.

**ACCEPTED (2026-12-23, KL-014G.3):**
- **Subagents:** hooks for SubagentStart/Stop, SessionEnd and Interrupt are installed with the owner's consent. Contract version 3 opens Claude `Subagents` for the VS Code panel; the stored approval is not widened, so the owner still approves it. Contract version 4 (approved 2026-12-23) opens Codex `Subagents` for the VS Code panel under the same rule, after two live runs delivered the start and stop of all four subagents. A third run lost one of two stops at the hook's two-second limit, so Codex hooks now get ten seconds; an approved repair renews existing installations. Contract version 5 (KL-014G.4) opens `Interrupt` for both VS Code panels under the same rule, after one live interrupt of each provider matched the provider's own record within a second.
- **Interrupted questions (approved 2026-12-23):** an interrupted turn sends no `Stop`, so its question or permission used to wait forever. Now another main turn closes it, because an open dialog blocks its turn: a verified question or permission of another known turn replaces it, and a verified `Stop` of another known turn resolves it when Claude also reports that nothing is in flight. A missing turn, a missing in-flight list or a hook from within a subagent proves nothing and leaves it open. Codex reports no in-flight list, so there only a new question replaces the old one. No approval was widened: both rules use capabilities the user already trusts.
- **Plan limits:** real sources only. Claude answers a `get_usage` control request of the user's own Claude program (every conversation, off until the user turns it on) or reports through the status line (terminal sessions, installed on request); Codex uses its read-only App Server in a short-lived process of Klauvie's own.
  - **Changed 2026-12-25 (KL-017):** the `get_usage` request exists only in a build with the Cargo feature `personal-claude-limits`, which is off by default and which the build script refuses for a release channel. [Anthropic's Agent SDK page](https://code.claude.com/docs/en/agent-sdk/overview) says that, unless previously approved, third-party products may not offer claude.ai login or rate limits. Every other build shows Claude limits only from the documented [status line](https://code.claude.com/docs/en/statusline), in terminal sessions, after the user's approval, and says that the VS Code panel has no supported source. A choice stored by a personal build stays stored and does nothing elsewhere.
  - **Changed 2026-12-26 (KL-018.1):** the owner decided that the public beta shows Claude limits too, also for chats in the VS Code panel. The documented way is a [Claude Code plugin](https://code.claude.com/docs/en/plugins/mods/overview): its `session.measure` event carries the limits the last answer reported. Klauvie adds such a plugin only after the user confirmed a dialog, marks it as experimental, and removes it on request. It asks Claude for nothing, so there is no polling, no retry and no rate limit to respect. `get_usage` stays in the personal build, because its distribution is still unclear.
- **Go to session (KL-014G.3):** the owner approved a local VS Code extension. It proves the window and the conversation before anything opens; when that is not possible, nothing opens and the reason is shown. Since 2026-12-24 the desktop popup and every row of the notification centre offer it too, through the same proof and by the session id stored with the notification. The popup may take the focus for that one hand-over to VS Code, because Windows allows it only to the focused application.
- **Session names:** user name, then provider title, then number. Prompt text is never kept.
- **Approval update:** a connected configuration can add newly verified events; they are never preselected.

**ACCEPTED (2026-12-23, KL-014G.4, final integration and stabilization):**
- **Codex subagents (owner decision):** further work and live tests are deferred. The code and tests stay; the known problems are in [BACKLOG.md](BACKLOG.md).
- **Stopped turns:** a verified `Interrupt` shows "Stopped", closes only its own turn's question or permission, and is never a finish. It makes no notification, sound or celebration, and running subagents are not marked finished.
- **Silent sessions:** after 30 minutes without any event a working session is shown as "No recent signal". This is display only; nothing is assumed finished.

Details: [DESKTOP.md](DESKTOP.md), [STORAGE.md](STORAGE.md), [IPC.md](IPC.md), [PROVIDER_COMPATIBILITY.md](PROVIDER_COMPATIBILITY.md).

**ACCEPTED (2026-12-26, KL-018.1 hotfix, premature "ready to review"):** the owner required that a chat with work still running is never reported as finished.
- **A `Stop` alone is not a finish.** Any background work Claude lists on it (shell command, monitor, workflow, MCP task or subagent) holds the notice back. This replaces the KL-014G.2 rule that only subagents did.
- **Long-running servers:** a shell older than 15 minutes stops holding the session at a `Stop` that no ended work explains. No timer, process tracking, transcript or message text is used.
- **One notice for a finish:** the finished turn is stored, so a repeated `Stop` is silent, and a new turn withdraws the old notice under the existing `Stop` approval.
- **Known limits** are listed in [DESKTOP.md](DESKTOP.md). When the provider's report cannot tell a server from a build, Klauvie stays silent rather than claiming a finish.

**ACCEPTED (2026-12-26, KL-018.1, question in plain text):** the owner asked that a question Claude writes in the chat is announced while its own background work still runs.
- **Only a question mark is looked for.** The hook program checks the end of `last_assistant_message` on Claude's main `Stop`, and only when that `Stop` lists work in flight. A yes or no leaves the program; the text is never forwarded, stored or logged. This narrows the hotfix rule above that message text is not used.
- **It runs under the existing `Stop` approval.** The event is the same one, and no stored approval is widened.
- **The question is a normal question notice** without content. It stays open until the user answers or the work ends; the finish is announced separately.
- **It is a hint, not proof.** What it misses is listed in [DESKTOP.md](DESKTOP.md).

**KL-014G CLOSED (2026-12-23):** the owner completed the user acceptance tests and approved Vie's visual, animation and interaction design. The owner reported testing the "Stopped" state and opening a notification from the popup live. Deferred work, missing evidence and distribution blockers stay open in [BACKLOG.md](BACKLOG.md); this closure approves neither a release nor distribution.

**APPROVED (2026-12-23, KL-015, first setup):** the seven-step flow in [ONBOARDING.md](ONBOARDING.md): full window, minimal progress, skippable steps, continues where it stopped. The Integrations screen is a section of Settings. KL-015A (foundation and detection) is implemented. KL-015B (the guided screens) is implemented: all seven screens open on a new installation. KL-015C part 1 is implemented: the fourth screen adds or repairs a hook after its own dialog, and removing a connection also takes out Klauvie's hooks. Part 2 is implemented: the same screen adds or updates the optional VS Code extension from the package beside Klauvie's program, through VS Code's own command line and after its own dialog. Part 3 is implemented: after the first real activity the setup offers Klauvie's approval in its own dialog, with nothing preselected, and an optional test message the user sends themselves. KL-015D part 1 is implemented: the Integrations screen answers in plain words what is installed, connected, allowed and missing, keeps technical details closed, and can start the setup again without touching hooks, approvals, sessions or preferences. Part 2 is implemented: Settings has six sections (General, Vie and personalization, Notifications, Integrations, Privacy and data, About) and the sidebar holds only Sessions, Session history and Settings. KL-015E (acceptance) ran the release app against isolated data with synthetic events; events from a live provider session and Vie's voice by ear still need the owner. Each later stage needs its own plan and approval.
- **Trust rule unchanged:** Klauvie's approval still needs a live delivery, so step 5 is the provider's own hook review, and Klauvie's approval follows the first real activity, usually in step 6. The setup never approves on its own.
- **Connected after a restart:** a valid approval, an intact hook and an answering receiver read as "Connected". Whether a real event arrived in this run is reported separately (`liveVerified`).
- **No false celebration:** the last screen celebrates only when at least one chosen tool was verified live in this run. If the saved progress can't be read, the app opens normally instead of holding the user in the setup.
- **One status, in Rust:** the connection status is computed in `klauvie-app` only. A real connection problem wins over an approval that needs renewing, and an unknown state is never shown as "Not set up".
- **Accepted breach, 320 px reflow (owner, 2026-12-23):** the setup screens lose content at a 320 px width (WCAG 2.2 SC 1.4.10). The owner accepts this for Klauvie only, because its main window cannot be smaller than 800×600 (`tauri.conf.json`). It stays recorded as a failed P0 check, not as a pass, and the general design rules do not change. It must be reviewed if the minimum window size drops or the app gets a page zoom. The real fix is a narrow layout for these screens; see IK-5 in [BACKLOG.md](BACKLOG.md).
- **Existing users** are never sent into the setup. Only an explicit restart resets its progress, and it changes nothing else.
- **Detection** is read-only, starts no program, runs only on request and never makes a finding trusted.

**ACCEPTED (2026-12-25, KL-016, Vie's voice):**
- **One voice:** the first release has one voice, Vie, in Turkish and English: 32 recordings made by the owner. No voice packs and no pack picker.
- **What speaks:** questions, permissions, ready to review, the plan limits (75 %, 90 %, reached, renewed) and three lines of the first setup. Claude and Codex have their own lines. Everything else stays silent.
- **One queue, one place:** a live notice is spoken once, by the main window or by the popup, whichever shows it. Lines never overlap and old notices are not spoken after a restart.
- **Limits speak from evidence only:** each threshold once per account, provider, window and period, from the provider's own reading. A failed turn is never announced as a used-up limit.
- **Setup:** the greeting plays on the first screen, "connected" only after a live event in this run, and "ready" when the setup ends connected without one. Nothing is said when no tool was connected.
- **Settings:** the voice is on at 35 % for new users; the switch, the volume and four topic switches are the user's, and an existing "off" is kept.
- **Distribution (changed 2026-12-25, KL-017):** the recordings stay out of Git. The owner confirmed that they were made on a paid plan with their own voice, so an installer may hold exactly the 32 listed ones (DEC-029, [AUDIO.md](../assets/vie/audio/AUDIO.md)).

Details: [DESKTOP.md](DESKTOP.md), [ONBOARDING.md](ONBOARDING.md).

## 12. Open decisions (do not silently decide)

- Default history selection (7 days recommended), automatic launch with Windows.
- Whether notification dismiss times and multiple-display behavior should be configurable in v0.1.0.
- Exact input-control APIs and security contract for direct reply (research only).
- Codex quota exhaustion detection beyond a generic failure/limit signal (must be tested).
- Before the `personal-claude-limits` feature could ever be distributed: whether Anthropic allows a third-party app to start the user's Claude program for a `get_usage` request ([legal and compliance](https://code.claude.com/docs/en/legal-and-compliance)). The request is experimental and its answer may change.
- Go to session for a closed Claude chat: since KL-017C the bridge has no Agent SDK, and no documented source says without a model call whether a closed chat still exists. Klauvie opens nothing then ([BACKLOG.md §5](BACKLOG.md), OG-2).
- Which CLI/panel/version combinations meet the initial support promise after the compatibility probe.

## 13. Branding, website, and AI development workflow (updated 2026-12-04)

### Product identity

- **APPROVED:** The product name is **Klauvie**, replacing the earlier working name Claudy.
- **APPROVED (2026-12-06):** Mascot name **Vie** and the English tagline **"Your little coding buddy."** Vie's artwork and the logo are final since 2026-12-26.
- **APPROVED (2026-12-06):** The application icon is the approved `icon.png` (local design references); Tauri icon sizes are generated from it without changes. **Changed 2026-12-25 (KL-017):** the owner asked for a final clover with colours independent of Vie. The closest of three redrawings to `icon.png` is in use, drawn at every size by `npm run icons`. **Approved as final 2026-12-26 (KL-018.1).**
- **DECIDED (2026-12-25, owner):** no official Claude, Anthropic, Codex or OpenAI logos. Klauvie draws its own provider marks and always writes the provider's name next to them.
- **PLANNED:** `klauvie.com` as a product website domain. Availability was reported by the user after a Hostinger lookup; ownership/registration is **not confirmed** here.
- **APPROVED DIRECTION:** Add a lightweight informational website, planned with Astro + Tailwind and free GitHub Pages hosting. This must **not delay** the first usable Windows desktop release.

### AI-assisted development roles

- **APPROVED:** Claude Opus 5.5 High is the designated UI/UX and visual-design lead (design system, desktop screens, mascot concept and animation direction).
- **APPROVED:** Implementation can alternate between Codex and Claude; choose the better-suited assistant per task.
- **APPROVED:** The project owner reviews architecture, changes, tests and commits, and learns Rust incrementally rather than relying on opaque one-shot implementation.
- **GUARDRAIL:** A design agent must not silently modify core architecture; an implementation agent must not silently replace an approved visual system. Proposals should be reviewed before cross-boundary changes.
- **GUARDRAIL:** No AI co-author trailers in commit messages. **Never commit, push, merge, tag, or release without explicit owner approval.**

---

## 14. Technical references checked 2026-12-04

- Claude Code official hooks: https://code.claude.com/docs/en/hooks
- Codex official hooks: https://learn.chatgpt.com/docs/hooks
- Codex official App Server protocol: https://learn.chatgpt.com/docs/app-server
- Tauri 2 system tray: https://v2.tauri.app/learn/system-tray/
- Claude Code usage limits overview: https://support.claude.com/en/articles/11145838-use-claude-code-with-your-pro-max-or-ultra-plan
- Codex usage limits overview: https://help.openai.com/en/articles/11369540-using-codex-with-your-chatgpt-plan

> **Interpretation rule:** This document records product decisions and engineering hypotheses. It is not proof that every provider feature is supported in every installed CLI or VS Code extension version. The compatibility probe establishes that evidence.

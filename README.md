# Klauvie

**Your little coding buddy.**

Klauvie is a planned open-source, local-first Windows desktop assistant for developers managing multiple **Claude Code** and **Codex** sessions in terminals and VS Code chat panels.

> **Status:** Planning / pre-alpha. There is **no working release** yet. Agent compatibility claims will be validated on Windows before public release.

## Why Klauvie?

Working across several projects should not require constantly checking which AI agent is waiting. Klauvie aims to provide a small system-tray companion, a session dashboard, and friendly mascot-guided notifications when supported agents need attention, finish a response, or report a verified rate-limit condition.

## v0.1.0 goals (planned, not implemented)

- Windows 10/11 first; Linux/macOS considered later.
- Rust modular monolith with Tauri 2, React/TypeScript and local SQLite.
- Claude Code and Codex session/event discovery in **verified** CLI and VS Code panel configurations.
- Questions, permission requests, response-ready states and supported limit alerts.
- Hybrid desktop UX: system tray, dashboard, and right-edge notifications led by a friendly mascot.
- User-selectable metadata retention of **7 or 30 days**.
- Desktop works without a proprietary VS Code bridge; an optional VS Code extension may improve navigation later.
- Explicit consent before editing provider hook settings; fail-safe behavior when Klauvie is closed.
- No automatic approvals, no sending replies to other agent sessions in v0.1.0, no cloud account required.

## Roadmap and working agreements

The Rust core, hook forwarder, local IPC and SQLite persistence are in place. Live `Stop` delivery has been verified on the Claude Code and Codex VS Code panels. The current work is the desktop app foundation and the session Dashboard. Only verified capabilities will be described as supported; see [provider compatibility](docs/PROVIDER_COMPATIBILITY.md).

- [Product decisions](docs/DECISIONS.md)
- [Desktop architecture](docs/DESKTOP.md)
- [Contributor / AI agent rules](AGENTS.md)
- [Development workflow](docs/DEVELOPMENT_WORKFLOW.md)

Development is learning-first: tasks are small, explained in terms of Rust concepts, and covered by tests. Commits, pushes, and releases require owner approval.

## Website

A future product site is planned at `klauvie.com` with static hosting. The website is **not live** and its domain ownership is not asserted here.

## License

Licensed under the [MIT License](LICENSE).

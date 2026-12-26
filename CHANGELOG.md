# Changelog

Klauvie has no public release yet. This file starts with what the first beta will contain. Versions follow [Semantic Versioning](https://semver.org).

## Unreleased: 0.1.0-beta.1

### What Klauvie does

- Notifications when a Claude Code or Codex chat in VS Code asks a question, finishes its turn or is interrupted, and when Claude needs a permission. Questions show their options.
- A question that Claude writes in the chat while its own background work still runs is announced too. Klauvie only checks for a question mark and keeps nothing of the text.
- A dashboard of your sessions, a notification centre with search and filters, and a session history.
- *Go to session*: opens the right VS Code window and chat with the optional Klauvie Bridge extension.
- Plan limits for Codex, and as an experimental option for Claude, in VS Code and in the terminal, with notices at 75 %, 90 %, reached and renewed.
- Vie, an animated 3D companion, with a recorded voice in English and Turkish.
- A guided first setup that connects nothing without your consent.
- English and Turkish throughout.
- History kept for 7 or 30 days on your computer. No telemetry.

### Installing and updating

- An installer for Windows 10 and 11 (x64) that needs no administrator rights. The uninstaller can take Klauvie's hooks out of Claude Code and Codex, and keeps your data unless you ask it to delete it.
- Signed in-app updates that download and install only when you click.

### Changed while preparing the beta

- Klauvie Bridge no longer contains the Claude Agent SDK. It reads open chats with the documented `claude agents --json` command. Closed Claude chats can therefore not be opened.
- Claude's plan limits through an undocumented request exist only in personal builds.
- The logo, app icons and provider marks are now original drawings.
- Vie, the logo and the icons are no longer under the MIT License but under their own [asset licence](ASSET_LICENSES.md). The code stays MIT, and copies published earlier keep the rights they came with.

### Fixed

- Deleting a notification also removes the daily backups that still held its text.
- `serde_json` was updated because of published security advisories.

### Known limits

- The installer has no Windows code-signing certificate, so SmartScreen may warn.
- Codex permission requests and terminal sessions produce no notifications.
- Tested on Windows 11 only.

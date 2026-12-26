# Changelog

Versions follow [Semantic Versioning](https://semver.org).

## 0.1.0-beta.2 (2026-12-26)

### Fixed

- An old Windows title bar with the name "Klauvie" could appear over Vie after a click on a desktop notification, for example on *Go to session* ([#61](https://github.com/alperrte/klauvie/issues/61)). Thanks to Kerem Kalyoncu for the report.

## 0.1.0-beta.1 (2026-12-26)

The first public beta.

### What Klauvie does

- Notifications when a Claude Code or Codex chat in VS Code asks a question or finishes its turn, and when Claude needs a permission. Questions show their options.
- Claude's interim messages while subagents or background commands run do not count as finished. A question that Claude writes in the chat during that time is announced: Klauvie only checks for a question mark and keeps nothing of the text.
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
- Vie, the logo and the icons are no longer under the MIT License but under their own [asset licence](ASSET_LICENSES.md). The code stays MIT, and copies published earlier keep the rights they came with. Vie's voice is also subject to the terms of ElevenLabs.

### Fixed

- Deleting a notification also removes the daily backups that still held its text.
- `serde_json` was updated because of published security advisories.

### Known limits

- The installer has no Windows code-signing certificate, so SmartScreen may warn.
- Codex permission requests and terminal sessions produce no notifications.
- After Claude starts a development server in the background, that chat gives no "ready to review" notice for the first 15 minutes. Claude does not say whether a command will ever end.
- Claude's plan limits are experimental. They were tested with sample values; the percentages of a real plan have not been compared with Claude's own display yet.
- Klauvie does not work when it is started as administrator.
- Tested on Windows 11 only.

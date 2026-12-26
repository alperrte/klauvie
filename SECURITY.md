# Security

## Reporting a vulnerability

Please do not describe a vulnerability in a public issue.

1. Open the [Security tab](https://github.com/alperrte/klauvie/security) of this repository and choose **Report a vulnerability**, if it is offered.
2. If it is not, open an issue that says only that you have a security report and need a private way to send it. Leave out every detail.

Useful in a report: the Klauvie version (**Settings → About**), your Windows version, the steps, and what an attacker gains. Please leave out tokens, chat contents and real project paths.

Klauvie is maintained by one person in their free time, so there is no promised response time. You will be named in the release notes if you wish.

## Supported versions

Klauvie is in beta. Only the [newest version](https://github.com/alperrte/klauvie/releases) gets fixes.

## What Klauvie protects

| Area | Protection |
| --- | --- |
| Events from Claude Code and Codex | Treated as untrusted. Limited in size, checked field by field, and only a fixed list of fields is passed on |
| Local channel between the hook program and the app | A Windows named pipe that only the same logon session can open, refuses remote clients and authenticates both ends with a random key |
| Notifications | Only from a connection you approved, and only for the kinds of events you chose. An approval never becomes wider by itself |
| Settings of Claude Code and Codex | Changed only after you agree to a plan that Klauvie shows. A backup is kept and other tools' hooks are not touched |
| The window | A strict content security policy without remote scripts. The notification window has fewer permissions than the main one |
| Data | A folder that only your Windows user can open. What Klauvie keeps: [PRIVACY.md](PRIVACY.md) |
| Updates | Only over HTTPS from this project's releases, installed only with the project's signature and your click |

## What it does not protect against

- A program that already runs under your Windows user, or an administrator. Such a program can read your files, use your logon session and change your settings.
- Weaknesses in Claude Code, Codex, VS Code, WebView2 or Windows.
- Secrets that a question or a description contains in a form Klauvie does not recognise. The masking is a safety net.

## The installer is not signed with a Windows certificate

Windows SmartScreen may therefore warn you. Download Klauvie only from this project's releases page and compare the SHA-256 value, as [the installation guide](docs/INSTALLATION.md) describes. The signature that updates carry is a different one: it lets an installed Klauvie check a new version, but Windows does not know it.

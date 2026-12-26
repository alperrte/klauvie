<p align="center">
  <img src="apps/desktop/src-tauri/icons/app-icon.svg" width="96" alt="Klauvie logo: a four-leaf clover">
</p>

<h1 align="center">Klauvie</h1>

<p align="center"><b>Your little coding buddy.</b></p>

<p align="center"><a href="README.tr.md">Türkçe</a> · <a href="docs/INSTALLATION.md">Installation</a> · <a href="PRIVACY.md">Privacy</a> · <a href="CHANGELOG.md">Changelog</a></p>

Klauvie is a free Windows app that watches your **Claude Code** and **Codex** chats in VS Code. When one of them asks a question, needs a permission or has finished its turn, Klauvie tells you, shows what it is about and takes you to the right chat.

Everything Klauvie records stays on your computer. There is no Klauvie account, no server, no advertising and no telemetry. The code is open source.

<p align="center"><b><a href="https://github.com/alperrte/klauvie/releases/tag/v0.1.0-beta.1">Download the first beta for Windows</a></b><br><sub>0.1.0-beta.1 · free · Windows 11 or 10, 64-bit</sub></p>

> [!NOTE]
> This is a beta, and its installer has no Windows code-signing certificate, so SmartScreen may warn you. [The installation guide](docs/INSTALLATION.md) shows how to check the file first.

![The Sessions screen: one chat is waiting for an answer, another is ready to review and a third is still active](docs/images/sessions-en.png)

<sub>The pictures on this page show the real interface with made-up projects and chats.</sub>

## What it does

**Tells you when a chat needs you.** A small window slides in at the edge of the screen, brought by Vie, Klauvie's jelly-like 3D companion. It never takes the keyboard away from what you are typing.

<p align="center"><img src="docs/images/popup-en.png" width="560" alt="A notification from Klauvie: a Claude Code chat asks a question"></p>

**Shows what is being asked.** Questions appear with their options. Claude permission requests appear with the tool and a short summary; words that look like secrets are masked. You answer in Claude Code or Codex: Klauvie only reads, it never answers a question or approves a permission for you.

![The Notifications screen with a question and its options open](docs/images/notifications-en.png)

**Takes you there.** *Go to session* brings the right VS Code window forward and opens the chat. This uses Klauvie Bridge, a small optional VS Code extension that comes with Klauvie.

**Keeps an eye on your plan limits.** Where a documented source exists, Klauvie shows how much of a limit is used and when it renews. It tells you at 75 %, 90 %, when a limit is reached and when it is renewed. When it does not know, it says so instead of guessing.

**Speaks two languages.** The whole app is in English and Turkish. Vie also has a recorded synthetic voice in both, which you can turn down or off. The recordings are part of the published installer only, so a build from this repository is silent.

## What is supported

| | Claude Code in VS Code | Codex in VS Code |
| --- | --- | --- |
| Turn finished, ready to review | Yes | Yes |
| Questions with their options | Yes | Yes |
| Permission requests | Yes | No |
| Subagents and interrupted turns | Yes | Partly: the end of a subagent is sometimes not reported |
| Go to session | Yes, for chats that are open | Yes |
| Plan limits | Experimental: turn it on under Integrations. Works in VS Code and in the terminal, needs Claude Code 2.1.287 or later | Yes, after you approve the connection |

- **Terminal sessions** of either tool do not produce notifications yet.
- "Ready to review" means that the turn stopped. Klauvie does not claim that the task succeeded.
- Klauvie depends on what the two tools report. An update of Claude Code or Codex can change this.

The evidence for each line, with versions and dates, is in [provider compatibility](docs/PROVIDER_COMPATIBILITY.md) (Turkish).

## Requirements

- Windows 10 (version 1709 or later) or Windows 11, 64-bit. Klauvie has been tested on Windows 11 only.
- Microsoft Edge WebView2, which Windows 11 already has.
- Claude Code or Codex in VS Code.

You do not need administrator rights, and Klauvie does not work when it is started as administrator. There is no macOS or Linux version.

## Getting started

1. Download `Klauvie_0.1.0-beta.1_x64-setup.exe` from the [release page](https://github.com/alperrte/klauvie/releases/tag/v0.1.0-beta.1) and run it. [The installation guide](docs/INSTALLATION.md) covers installing, updating and uninstalling.
2. At the first start, Klauvie looks for Claude Code and Codex and shows what it would add. It adds nothing before you agree, and it keeps a backup of the settings it changes.
3. Codex asks you to review the new hooks in its own window. Klauvie cannot do that for you.
4. Send a message in a chat. When its first event arrives, you choose which events may notify you.

You can skip all of this and return to it in **Settings → Integrations**.

**Updates:** Klauvie looks for a new version on GitHub about once a day, which you can switch off. It downloads and installs one only when you click. An installed package must carry the project's signature.

**Uninstalling:** use Windows Settings → Apps. The uninstaller asks whether to remove Klauvie's hooks, and keeps your history unless you choose to delete it.

## Privacy

Klauvie stores its data in `%LOCALAPPDATA%\Klauvie` on your computer: project folders, session names and states, and the questions and permission summaries it showed you. Finished history is deleted after 7 days, or 30 if you prefer.

It does not store the messages you send, the answers you receive, your code or terminal output. The tools do hand some of that to Klauvie's hook program, which passes on only a fixed list of fields. [PRIVACY.md](PRIVACY.md) describes exactly what is received, what is kept and when Klauvie uses the network.

## Known limits

- The installer has no Windows code-signing certificate.
- Codex permission requests and terminal sessions are not covered (see the table above).
- Notifications that arrive while Klauvie is closed are missed.
- Klauvie Bridge cannot open a Claude chat that has been closed.
- Claude plan limits are experimental and off until you turn them on. An update of Claude Code can stop them; everything else keeps working.

Everything that is open is listed in the [backlog](docs/BACKLOG.md) (Turkish).

## Build from source

You need Windows, [Rust](https://rustup.rs) with the MSVC build tools (CI uses 1.100.1) and Node.js 26.

```powershell
cd apps/desktop
npm ci
npm run tauri build -- --no-bundle
```

The app is `target\release\klauvie-desktop.exe`. The hook program is a separate binary that has to be next to it:

```powershell
cargo build --release -p klauvie-hook
```

`npm run installer -- prerelease` builds the complete Windows installer instead, with the hook program and Klauvie Bridge. See the [development workflow](docs/DEVELOPMENT_WORKFLOW.md).

Klauvie is a Rust workspace with a Tauri 2 window, a React and TypeScript interface and a local SQLite database.

| Folder | What it holds |
| --- | --- |
| `crates/` | Domain rules, storage, IPC, hook integrations and the application layer |
| `binaries/klauvie-hook` | The short-lived program that Claude Code and Codex start |
| `apps/desktop` | The window, the tray and the interface |
| `apps/vscode-bridge` | Klauvie Bridge |
| `assets/vie` | The sources of Vie |

## Feedback and contributing

Klauvie is a beta made by one person, so a short note about what confused you is as useful as a bug report. [Open an issue](https://github.com/alperrte/klauvie/issues/new/choose) and pick a form: bug, idea or beta feedback. Testers will find a step-by-step guide in the [beta tester guide](docs/BETA-TESTER-GUIDE.md) (Turkish).

For code, read [CONTRIBUTING.md](CONTRIBUTING.md) first. If you found a vulnerability, follow [SECURITY.md](SECURITY.md) instead of opening an issue about it.

## Licences

| Part | Licence |
| --- | --- |
| The code | [MIT](LICENSE) |
| Vie, the logo and icons, and Vie's voice | Not MIT. The [asset licence](ASSET_LICENSES.md) lets you use them as part of Klauvie, not in other products. The voice was made with ElevenLabs and is also subject to their [terms](https://elevenlabs.io/terms-of-use) and [use policy](https://elevenlabs.io/use-policy) |
| Open-source packages inside Klauvie | Their own licences, listed in [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt) |

## Trademarks

Klauvie is an independent application and is not affiliated with, endorsed by, or sponsored by Anthropic or OpenAI. Claude and Codex are trademarks of their respective owners.

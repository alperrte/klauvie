# KL-001 Agent Compatibility Probe

This standalone Rust binary reads one command-hook JSON object from stdin. Pass the provider explicitly because both providers use the same field names and several of the same event names.

## KL-001B — Salt okunur yapılandırma keşfi

PowerShell’de depo kökünden çalıştırın. Örnek yolları incelemek istediğiniz dizinlerle değiştirin. `--claude-dir`, `--codex-dir` ve `--project` seçenekleri birden fazla kez kullanılabilir.

```powershell
Set-Location .\spikes\agent-compatibility
cargo run --quiet -- discover --claude-dir 'C:\AgentConfigs\ClaudeWork' --claude-dir 'C:\AgentConfigs\ClaudePersonal' --codex-dir 'C:\AgentConfigs\CodexWork' --project 'C:\Projects\Example'
```

| Kaynak | Keşfedilen yapılandırmalar |
| --- | --- |
| Claude kullanıcı dizini | Windows kullanıcı dizininin altındaki `.claude`, keşif sürecine gelen `CLAUDE_CONFIG_DIR` ve açıkça verilen Claude dizinlerindeki `settings.json`. Ayrı kullanıcı dizinleri bağımsız yapılandırma olarak görünür. [Claude ortam değişkenleri](https://code.claude.com/docs/en/env-vars) · [Claude ayar dosyaları](https://code.claude.com/docs/en/settings) |
| Codex kullanıcı dizini | Windows kullanıcı dizininin altındaki `.codex`, keşif sürecine gelen `CODEX_HOME` ve açıkça verilen Codex dizinlerindeki `config.toml`, `hooks.json` ve aynı seviyedeki `<profil>.config.toml` dosyaları. [Codex ortam değişkenleri](https://learn.chatgpt.com/docs/config-file/environment-variables) · [Codex yapılandırması](https://learn.chatgpt.com/docs/config-file/config-basic) · [Codex hook dosyaları](https://learn.chatgpt.com/docs/hooks#where-codex-looks-for-hooks) |
| Belirtilen proje dizinleri | Claude için `.claude/settings.json` ve `.claude/settings.local.json`. Codex için `.codex/config.toml` ve `.codex/hooks.json`. İlgili alt klasörleri ayrı `--project` girdileriyle belirtebilirsiniz. [Claude ayar dosyaları](https://code.claude.com/docs/en/settings) · [Codex yapılandırması](https://learn.chatgpt.com/docs/config-file/config-basic) · [Codex hook dosyaları](https://learn.chatgpt.com/docs/hooks#where-codex-looks-for-hooks) |

`discover` bir JSON dizisi döndürür. Her kaydın `id` alanında sağlayıcı ve dosya sisteminde çözümlenen dizin yolu bulunur. Aynı sağlayıcı ve mevcut dizin bir kez listelenir, tüm keşif kaynakları korunur. Dosya girdileri adlarını, kapsamlarını ve doğrulama durumlarını gösterir. Bir Codex profili, dizin kimliğiyle birlikte dosya adı üzerinden ayırt edilir. Varsayılan ve ortam değişkeniyle belirtilen dizinler aday olarak birlikte listelenir. Göreli yollar keşif komutunun çalışma dizinine göre yorumlanır.

Doğrulama JSON nesnesi ve TOML sözdizimiyle sınırlıdır. Dosya başına sınır 1 MiB’dir. Keşif yalnızca listedeki yapılandırma dosyalarını açar. Dizinleri özyinelemeli taramaz ve yapılandırma içeriğini ya da ayrıştırıcı hata ayrıntılarını çıktıya eklemez. Bağlantı olarak görünen proje yapılandırma dizinleri ve ayar dosyaları atlanır. Windows’ta bu kontrol reparse point’leri de kapsar. İlk keşif bir dizini veya içindeki ayar dosyalarını bulamazsa durum çıktıda ayrı görünür.

Etkin profil, proje güveni, sağlayıcı ayarlarının birleşimi ve başka süreçlerin ortam değişkenleri bu komutun kapsamı dışındadır. Eski Codex `[profiles.*]` tabloları ayrı profil olarak listelenmez. VS Code profilleri düzenleyiciye aittir. Açık VS Code pencerelerini bir sağlayıcı yapılandırmasına bağlamak canlı doğrulama gerektirir. Hook olayları varsa `(provider, session_id)` üzerinden ayırt edilir. `session_id` eksikse proje yolu oturum anahtarına dönüşmez. [Codex profil biçimleri](https://learn.chatgpt.com/docs/config-file/config-advanced#profiles) · [VS Code profilleri](https://code.visualstudio.com/docs/configure/profiles)

## Run on Windows

From the repository root, in PowerShell with Rust and Cargo on PATH:

```powershell
Set-Location .\spikes\agent-compatibility
Get-Content -Raw .\tests\fixtures\claude-permission.json | cargo run --quiet -- claude --preview
Get-Content -Raw .\tests\fixtures\codex-stop.json | cargo run --quiet -- codex --preview
cargo fmt --check
cargo clippy -- -D warnings
cargo test
```

`--preview` emits one JSON line with `provider`, `event_type`, `session_id`, and `cwd`. The probe reads at most 1 MiB plus one byte to detect oversize input. Missing or null identity fields appear as `null`, as do blank, oversized, or control-character-containing metadata strings. Invalid payloads produce a fixed diagnostic on stderr and exit 1 in preview mode. With a valid provider argument and no preview flag, the probe consumes the event, emits no output, and exits 0 even if the payload is malformed. The probe itself writes no files.

Preview output is an allowlist. It includes the supplied session ID and directory as local metadata, so use a scratch project and redact both before sharing evidence. Extra payload fields such as prompts, assistant text, tool data, and transcript paths are ignored. Unsupported event names appear as `unknown` without reproducing the supplied name.

## Provider research

| Surface | Documented | Requires a live check |
| --- | --- | --- |
| Claude Code CLI | Command hooks, project-local settings, session start/end, permission requests, stop, notifications, and stop failures. [Hook reference](https://code.claude.com/docs/en/hooks) | Windows command launch, event sequences, session continuity, and trigger coverage on the installed version. |
| Claude Code VS Code panel | The extension reads Claude settings, can show loaded hooks, and has documented `permission_prompt` notification timing through its SDK host. [VS Code guide](https://code.claude.com/docs/en/vs-code) · [Notification reference](https://code.claude.com/docs/en/hooks#notification) | Delivery and payloads for individual events, permission-dialog coverage, and the meaning of closing a tab versus ending a session. |
| Codex CLI | Command hooks, trusted project configuration and hook review. Session start/end, permission requests, stop, and interrupt are documented. [Hook reference](https://learn.chatgpt.com/docs/hooks) | Windows launch and output handling, event delivery on the selected build, and which approval paths trigger a hook. |
| Codex VS Code panel | The IDE shares Codex configuration with the CLI. The linked IDE settings reference leaves project hook discovery, trust review, and event delivery in the panel unverified. [IDE settings](https://learn.chatgpt.com/docs/ide/settings) | Every configured event, including where the panel offers hook review and how it handles Windows versus WSL. |

- Both hook references use `hook_event_name`, `session_id`, and `cwd` in stdin JSON. The references also describe `transcript_path` and event-dependent fields such as tool inputs or the last assistant message. Codex turn-scoped events can include `turn_id`. Claude can include `prompt_id` once a prompt exists. Treat `cwd` as the reported working directory. Compare sessions by provider and session ID when available. [Claude input](https://code.claude.com/docs/en/hooks#common-input-fields) · [Codex input](https://learn.chatgpt.com/docs/hooks#common-input-fields)
- The probe maps `SessionStart`, `SessionEnd`, `PermissionRequest`, and `Stop` for both providers. It also maps Claude `Notification` and `StopFailure`, and Codex `Interrupt`. Start hooks can also fire on resume or compaction. A permission request is an approval signal for the covered path, while a stop is a turn boundary signal. Task success and coverage of arbitrary questions or IDE dialogs remain unverified. Codex `notify` is a separate `agent-turn-complete` mechanism with JSON in a command-line argument. This spike uses stdin hooks. [Claude hooks](https://code.claude.com/docs/en/hooks) · [Codex hooks](https://learn.chatgpt.com/docs/hooks) · [Codex advanced configuration](https://learn.chatgpt.com/docs/config-file/config-advanced#notifications)
- Claude `StopFailure` with `error: "rate_limit"` produces `rate_limited`. Treat the quota bucket, exhaustion, and reset time as unknown. Claude also documents `quota_auto_resume_*` notifications about waits or resumes. This probe reports them as generic notifications. Codex `PostModelRequest` can report a failed attempt, error text, and token counts. Those fields provide no documented structured quota signal for this probe. Codex App Server documents separate account rate-limit RPCs and notifications. Access to an existing panel through those interfaces is unverified and outside this spike. [Claude hooks](https://code.claude.com/docs/en/hooks#stopfailure) · [Claude notifications](https://code.claude.com/docs/en/hooks#notification) · [Codex model hooks](https://learn.chatgpt.com/docs/hooks#premodelrequest-and-postmodelrequest) · [Codex App Server](https://learn.chatgpt.com/docs/app-server)

## Manual test on a disposable workspace

Run this procedure only after the owner approves the temporary hooks and any required workspace or hook trust changes. Use a fresh disposable local Git workspace with dummy files and a short path without spaces. Make any setup changes only there. Leave existing user, system, managed, and shared project settings alone. Build the probe with `cargo build --release` in this spike and place a copy of `target\release\agent-compatibility.exe` beside the temporary wrapper in the scratch workspace.

For live evidence, create this temporary `capture.cmd` with Windows CRLF line endings. Pass a fixed provider and surface label as command arguments. The wrapper inherits stdin, redirects only preview metadata to the scratch log, and keeps diagnostics off the provider's hook output. For Codex `Stop`, pass the third argument `stop` to return neutral JSON, since the event-specific reference asks for JSON on stdout. Verify hook launch on each installed provider and surface.

```bat
@echo off
setlocal DisableDelayedExpansion
"%~dp0agent-compatibility.exe" %1 --preview >> "%~dp0%2.log" 2>nul
if "%~3"=="stop" echo {}
exit /b 0
```

Use this per-event config shape. Replace the example path with the absolute path to the scratch wrapper. Repeat the event entry for each event in the table. Use a two-second timeout for the listed events.

```json
{
  "hooks": {
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "shell": "powershell",
            "command": "& 'C:\\Scratch\\Probe\\capture.cmd' claude claude-cli",
            "timeout": 2
          }
        ]
      }
    ]
  }
}
```

For Codex, omit `shell` and use `"command": "C:\\Scratch\\Probe\\capture.cmd codex codex-cli"` for this native Windows example. Append ` stop` to the Codex `Stop` command. Choose the matching label for each surface and run one configuration at a time. Check the hook review UI before opening a fresh test session. [Claude configuration](https://code.claude.com/docs/en/hooks#configuration) · [Codex configuration](https://learn.chatgpt.com/docs/hooks#config-shape)

| Test | Temporary configuration and launch | Events to check |
| --- | --- | --- |
| Claude CLI | Add `.claude/settings.local.json` in the scratch workspace. Launch interactive `claude` from a VS Code integrated terminal and inspect `/hooks`. | `SessionStart`, `PermissionRequest`, `Notification`, `Stop`, `StopFailure`, `SessionEnd` |
| Claude VS Code panel | Use scratch `.claude/settings.local.json` with label `claude-panel`. Open a fresh local Claude panel and check the loaded hooks in Customize if available. | Same Claude events. Leave one permission prompt unanswered for several seconds to check `Notification` separately, then respond manually. |
| Codex CLI | Add `.codex/hooks.json` in the trusted scratch project. Launch interactive `codex` from a VS Code integrated terminal. Review the exact scratch hooks in `/hooks` and trust them only with explicit approval. Reopen a fresh session after review. | `SessionStart`, `PermissionRequest`, `Stop`, `Interrupt`, `SessionEnd` |
| Codex VS Code panel | Use scratch `.codex/hooks.json` with label `codex-panel`. Open a fresh local Codex panel. Use the product's normal hook review if offered. If the panel provides no way to confirm activation, record it as unverified. Record whether it runs natively or in WSL. This command example targets native Windows. | Same Codex events, with panel delivery recorded independently. |

For each surface:

1. Record the Windows build, VS Code version, provider/runtime version, extension version if applicable, and the hook source and trust state. Open two fresh sessions in the same folder. Check for distinct session IDs with the same `cwd`, and check that multiple events within a session carry the same ID when reported.
2. Submit a harmless short prompt for a text-only response and look for `stop`. Request a benign tool operation that requires approval under the existing policy, such as a shell action the current setup already prompts for. Decline manually and check the permission hook and the provider's normal prompt. If no dialog appears, record the trigger as unverified. On Codex, also interrupt one active turn using the native UI.
3. End a session with the provider's normal action. In the panels, record tab close and session end as separate actions when the UI allows it. For limits, record only naturally encountered signals. If no limit occurs, mark that case unverified. A synthetic rate-limit fixture exercises the parser only.
4. Record the action, event order, absent fields, duplicates, any hook errors, and whether the provider continued normally. Record window/thread focus routing as untested by this probe. After closing the scratch sessions, remove only the temporary entries and captured logs, and revoke scratch hook or workspace trust added for the test using the provider's normal UI where available. Retain version notes and redacted metadata only.

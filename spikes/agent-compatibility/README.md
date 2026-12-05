# KL-001 Agent Compatibility Probe

This standalone Rust binary reads one command-hook JSON object from stdin. Pass the provider explicitly because both providers use the same field names and several of the same event names.

## KL-002 — Olay yakalama

[Uyumluluk raporu](COMPATIBILITY_REPORT.md) Claude ve Codex panellerindeki canlı `Stop` sonuçlarını, doğrulanmamış yetenekleri ve [KL-003 mimari notlarını](COMPATIBILITY_REPORT.md#mimari-notlar-ve-kl-003-planı) içerir. Hook kullanmadan önce `cargo build --release` ile derleyin.

```text
agent-compatibility capture <claude|codex> <terminal|panel> <yapılandırma-dizini> <anahtar-dosyası> <kayıt-dizini> [--profile <codex-profili>]
```

`discover` komutuyla yapılandırma adayını seçin. `capture`, verilen mevcut dizini KL-001B ile aynı kuralla çözümler. Yüzey ve varsa Codex profili operatörün belirttiği test etiketleridir. Belli bir VS Code penceresinin veya etkin profilin otomatik olarak saptandığını göstermez.

`capture` tek `stdin` olayından, mevcut ve sadece bu deneye ayrılmış kayıt dizinine bir JSON dosyası yazabilir. Dosyalara yalnızca sağlayıcı, yüzey, olay türü, yerel gözlem zamanı ve takma kimlikler girer. 32 baytlık çalışmaya özel anahtarla hesaplanan takma kimlikler, aynı çalışmada oturum ve yapılandırma karşılaştırmasına izin verir. Bildirilen çalışma dizini doğrudan takma kimliğe dönüştürülür. Eksik alanlar `null` kalır. Eşzamanlı çağrılar ayrı dosyalar üretir ve tekrarları korur. Dosyaları oturumlar kapandıktan sonra okuyun. Anahtarı raporla paylaşmayın. Kayıtlar veya anahtar kullanılamazsa yakalayıcı sessizce başarı koduyla çıkar. İlk denemede beklenen bir kayıt dosyasıyla zinciri kontrol edin.

### Geçici Windows kurulumu için onay taslağı

Yalnızca açık onaydan sonra ayrı bir yerel deneme alanında çalıştırın. Örnek yolları, boşluk ve tek tırnak içermeyen yerel deneme yollarıyla değiştirin. Derlenmiş exe, sarmalayıcı, test anahtarı ve kayıt dizini bu alanda bulunur. Anahtarı işletim sisteminin rastgele sayı üreticisinden oluşturun.

```powershell
$testRoot = 'C:\KlauvieTest'
$keyPath = Join-Path $testRoot 'evidence.key'
if (Test-Path -LiteralPath $keyPath) { throw 'Yeni bir deneme dizini seçin.' }
New-Item -ItemType Directory -Path (Join-Path $testRoot 'evidence') -Force | Out-Null
$keyBytes = New-Object byte[] 32
$random = [System.Security.Cryptography.RandomNumberGenerator]::Create()
try { $random.GetBytes($keyBytes) } finally { $random.Dispose() }
[IO.File]::WriteAllBytes($keyPath, $keyBytes)
```

Aşağıdaki `capture-hook.cmd` dosyasını Windows CRLF satır sonlarıyla exe’nin yanına kaydedin. Komut argümanlarını deneme ayarları belirler. Sağlayıcı girdisi doğrudan `stdin` olarak kalır. Yalnızca Codex `Stop` girdisi için `stop` etiketi kullanılır ve sarmalayıcı sağlayıcıya nötr `{}` döndürür. [Codex Stop çıktısı](https://learn.chatgpt.com/docs/hooks#stop)

```bat
@echo off
setlocal DisableDelayedExpansion
if exist "%~dp0agent-compatibility.exe" "%~dp0agent-compatibility.exe" capture "%~1" "%~2" "%~4" "%~dp0evidence.key" "%~dp0evidence" %5 %6 >nul 2>nul
if "%~1:%~3"=="codex:stop" echo {}
exit /b 0
```

Bu PowerShell örneği yalnızca JSON’u ekrana basar. `$provider` ve `$surface` değerlerini her deneme için değiştirin. `$configDir` denemede gerçekten kullanılacak yapılandırma dizinidir. Sonucu onaylı boş deneme projesindeki Claude `.claude/settings.local.json` veya Codex `.codex/hooks.json` dosyası olarak kaydedin. Bir Codex CLI profili kullanırken komuta, profil adıyla birlikte `--profile` argümanını ekleyin.

```powershell
$provider = 'claude' # claude veya codex
$surface = 'terminal' # terminal veya panel
$configDir = 'C:\KlauvieTest\claude-terminal\.claude'
$wrapper = 'C:\KlauvieTest\capture-hook.cmd'
$events = @('SessionStart', 'UserPromptSubmit', 'PreToolUse', 'PostToolUse',
            'PermissionRequest', 'Stop', 'SessionEnd')
if ($provider -eq 'claude') {
    $events += @('PostToolUseFailure', 'Notification', 'Elicitation', 'ElicitationResult', 'StopFailure')
} else {
    $events += @('Interrupt', 'PostModelRequest')
}
$hooks = [ordered]@{}
foreach ($event in $events) {
    $mode = if ($provider -eq 'codex' -and $event -eq 'Stop') { 'stop' } else { 'observe' }
    $handler = [ordered]@{ type = 'command'; timeout = 2 }
    if ($provider -eq 'claude') {
        $handler.shell = 'powershell'
        $handler.onFailure = 'continue'
        $handler.command = "& '$wrapper' claude $surface $mode '$configDir'"
    } else {
        $handler.command = "$wrapper codex $surface $mode $configDir"
    }
    $hooks[$event] = @(@{ hooks = @($handler) })
}
@{ hooks = $hooks } | ConvertTo-Json -Depth 8
```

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

`--preview`, `provider`, `event_type`, `session_id` ve `cwd` alanlarını tek JSON satırında gösterir. Sınır aşımını tespit etmek için en fazla 1 MiB ve bir bayt daha okunur. Eksik, boş, sınırı aşan veya kontrol karakteri içeren kimlik alanları `null` görünür. Hatalı girdi önizlemede sabit bir stderr iletisi ve 1 çıkış kodu üretir. Yalnızca sağlayıcı argümanıyla çalıştırıldığında süreç girdiyi işler ve hatalı veride de sessizce 0 koduyla çıkar. Bu iki modda dosya yazımı yapılmaz.

Preview output is an allowlist. It includes the supplied session ID and directory as local metadata, so use a scratch project and redact both before sharing evidence. Extra payload fields such as prompts, assistant text, tool data, and transcript paths are ignored. Unsupported event names appear as `unknown` without reproducing the supplied name.

## Provider research

| Yüzey | Canlı sonuç | Açık kontroller |
| --- | --- | --- |
| Claude Code CLI | UNKNOWN | Windows’ta gerçek hook teslimi ve olay kapsamı. [Hook referansı](https://code.claude.com/docs/en/hooks) |
| Claude Code VS Code paneli | VERIFIED · Bir `Stop`, oturum kimliği ve test workspace’i | Çoklu oturum, izin isteği, kullanıcı girdisi bekleme ve pencere eşleşmesi. [VS Code kılavuzu](https://code.claude.com/docs/en/vs-code) |
| Codex CLI | UNKNOWN | Windows’ta gerçek hook teslimi ve olay kapsamı. [Hook referansı](https://learn.chatgpt.com/docs/hooks) |
| Codex VS Code paneli | VERIFIED · `Stop`, oturum kimliği ve aynı workspace’te ayrı ve ortak `CODEX_HOME` ile çoklu oturum | İzin isteği, kullanıcı girdisi bekleme, pencere eşleşmesi ve WSL. [IDE ayarları](https://learn.chatgpt.com/docs/ide/settings) |

- Both hook references use `hook_event_name`, `session_id`, and `cwd` in stdin JSON. The references also describe `transcript_path` and event-dependent fields such as tool inputs or the last assistant message. Codex turn-scoped events can include `turn_id`. Claude can include `prompt_id` once a prompt exists. Treat `cwd` as the reported working directory. Compare sessions by provider and session ID when available. [Claude input](https://code.claude.com/docs/en/hooks#common-input-fields) · [Codex input](https://learn.chatgpt.com/docs/hooks#common-input-fields)
- The probe maps `SessionStart`, `SessionEnd`, `PermissionRequest`, and `Stop` for both providers. It also maps Claude `Notification` and `StopFailure`, and Codex `Interrupt`. Start hooks can also fire on resume or compaction. A permission request is an approval signal for the covered path, while a stop is a turn boundary signal. Task success and coverage of arbitrary questions or IDE dialogs remain unverified. Codex `notify` is a separate `agent-turn-complete` mechanism with JSON in a command-line argument. This spike uses stdin hooks. [Claude hooks](https://code.claude.com/docs/en/hooks) · [Codex hooks](https://learn.chatgpt.com/docs/hooks) · [Codex advanced configuration](https://learn.chatgpt.com/docs/config-file/config-advanced#notifications)
- Claude `StopFailure` with `error: "rate_limit"` produces `rate_limited`. Treat the quota bucket, exhaustion, and reset time as unknown. Claude also documents `quota_auto_resume_*` notifications about waits or resumes. This probe reports them as generic notifications. Codex `PostModelRequest` can report a failed attempt, error text, and token counts. Those fields provide no documented structured quota signal for this probe. Codex App Server documents separate account rate-limit RPCs and notifications. Access to an existing panel through those interfaces is unverified and outside this spike. [Claude hooks](https://code.claude.com/docs/en/hooks#stopfailure) · [Claude notifications](https://code.claude.com/docs/en/hooks#notification) · [Codex model hooks](https://learn.chatgpt.com/docs/hooks#premodelrequest-and-postmodelrequest) · [Codex App Server](https://learn.chatgpt.com/docs/app-server)

Canlı testler için [KL-002 yakalama akışını](#kl-002--olay-yakalama) ve [onay planını](COMPATIBILITY_REPORT.md#onaydan-sonra-çalıştırılacak-plan) kullanın. `--preview` yerel inceleme içindir ve ham oturum kimliğini ve çalışma dizinini ekrana yazabilir.

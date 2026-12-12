

## Codex genişletilmiş olay desteği (KL-008, Codex 0.177.3)

Kaynak: VS Code eklentisi `openai.chatgpt-26.1209.32027` ile gelen `codex.exe` 0.177.3 içindeki hook giriş şemaları. Bu bir belge okumasıdır, canlı kanıt değildir. Üretim sözleşmesi (sürüm 2) değişmedi: Codex için yalnızca `Stop` ve P2 canlı doğrulanmıştır.

| Olay | Adapter ve normalizasyon | Üretim sözleşmesi | Durum |
| --- | --- | --- | --- |
| `Stop`, P2 | Var | İzinli | VERIFIED |
| `PermissionRequest` (P1 izin) | `Attention(Permission)`, `turn_id` ile | Kapalı. Sözleşme `CodexPermissionRequest`i hiçbir yüzeyde izinli saymaz | Canlı doğrulama bekliyor |
| `request_user_input` (P1 soru) | `PreToolUse` ile `Attention(Question)`. Aynı aracın `PermissionRequest`'i ikinci bildirim üretmez | VS Code paneli için açık. `CodexRequestUserInput` kullanıcının açık onayıyla etkinleşir, eski onaylar genişlemez | Canlı doğrulandı (VS Code eklentisi aracı `request_user_input_async` adıyla çağırır; eski ad da eşlenir) |
| `UserPromptSubmit`, `PreToolUse`, `PostToolUse` | Etkinlik olarak işlenir | Sözleşme dışı, etkinlik yalnız gözlemdir | Kurulu hook'larda var, canlı etkisi doğrulanmadı |
| `SessionStart`, `SessionEnd` | Ayrıştırılır. `SessionEnd` yalnız sıralı olayda yaşam döngüsünü bitirir, hook olayları sıralı değildir | Kapalı | Hook planında YOK, kurulum onayı ve Codex yeniden güveni gerekir. Beklemede |
| `Interrupt` | Ayrıştırılır, `Unknown` | Kapalı | Etkisi (bekleyen dikkati kapatma) doğrulanmadan eşlenmedi. Beklemede |
| `SubagentStart`, `SubagentStop` | `Unknown`. Ana oturumun bitişi sayılmaz | Kapalı | Hook planında YOK. Beklemede |

`turn_id` artık Codex için opak `TurnId` olarak taşınır. Böylece kalıcı dikkat turu ve aynı tur `Stop` kuralı Codex'e de uygulanır. Ham komut, araç girdisi ve son asistan mesajı taşınmaz.

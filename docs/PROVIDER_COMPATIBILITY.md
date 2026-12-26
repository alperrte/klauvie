# Sağlayıcı uyumluluğu

Klauvie'nin Claude Code ve Codex'ten neyi, hangi kanıtla desteklediği. Kısa tablo [README.md](../README.md#what-is-supported) içindedir; buradaki ayrıntılar onun dayanağıdır.

| | Claude Code (VS Code) | Codex (VS Code) |
| --- | --- | --- |
| Tur bitti (`Stop`) | Canlı doğrulandı | Canlı doğrulandı |
| Soru | Canlı doğrulandı | Canlı doğrulandı |
| İzin isteği | Canlı doğrulandı | Kapalı: canlı kanıt yok |
| Alt ajanlar | Canlı doğrulandı | Olaylar canlı geldi, bir bitiş ulaşmadı; ek destek V1 sonrasına bırakıldı |
| Kesinti | Olay canlı geldi | Olay canlı geldi |
| Oturuma git | Canlı doğrulandı, yalnızca açık sohbetler | Canlı doğrulandı |
| Plan limitleri, dağıtılan sürüm | **Deneysel.** Klauvie eklentisi (VS Code ve terminal) ya da durum satırı (terminal). Eklentinin yüklenip olayı ilettiği Claude Code 2.1.358 ile görüldü; gerçek bir planın yüzdeleri henüz görülmedi | Canlı doğrulandı |

- Terminal (CLI) oturumlarının olayları üretim sözleşmesinde kapalıdır: `production_allowed`, `VsCodePanel` dışındaki her yüzeyi reddeder.
- Yalnızca Windows 11'de denendi.

## Codex genişletilmiş olay desteği (KL-008, Codex 0.177.3)

Kaynak: VS Code eklentisi `openai.chatgpt-26.1209.32027` ile gelen `codex.exe` 0.177.3 içindeki hook giriş şemaları. Bu bir belge okumasıdır, canlı kanıt değildir. Üretim sözleşmesinin güncel hali (sürüm 5) ve canlı kanıtlar aşağıdaki tablodadır.

| Olay | Adapter ve normalizasyon | Üretim sözleşmesi | Durum |
| --- | --- | --- | --- |
| `Stop`, P2 | Var | İzinli | VERIFIED |
| `PermissionRequest` (P1 izin) | `Attention(Permission)`, `turn_id` ile | Kapalı. Sözleşme `CodexPermissionRequest`i hiçbir yüzeyde izinli saymaz | Canlı doğrulama bekliyor |
| `request_user_input` (P1 soru) | `PreToolUse` ile `Attention(Question)`. Aynı aracın `PermissionRequest`'i ikinci bildirim üretmez | VS Code paneli için açık. `CodexRequestUserInput` kullanıcının açık onayıyla etkinleşir, eski onaylar genişlemez | Canlı doğrulandı (VS Code eklentisi aracı `request_user_input_async` adıyla çağırır; eski ad da eşlenir) |
| `UserPromptSubmit`, `PreToolUse`, `PostToolUse` | Etkinlik olarak işlenir | Sözleşme dışı, etkinlik yalnız gözlemdir | Kurulu hook'larda var, canlı etkisi doğrulanmadı |
| `SessionStart`, `SessionEnd` | Ayrıştırılır. Sırasız `SessionEnd` açık alt ajanları kapatır, oturumu kalıcı bitirmez, bilinmeyen bir oturum için kayıt oluşturmaz | `SessionEnd`, `Subagents` onayıyla birlikte açılır | `SessionEnd` hook'u kurulu. Codex'ten ilk canlı `SessionEnd` 23 Aralık 2026 18:13:20'de geldi; onaylı etkisi denenmedi |
| `Interrupt` | `Interrupted`: tur durduruldu, tamamlanmadı | VS Code paneli için açık (sürüm 5). Kullanıcının açık onayıyla etkinleşir, eski onaylar genişlemez | Olay canlı geldi: 23 Aralık 2026 16:20:59.88, Codex'in kendi `turn_aborted`/`interrupted` kaydından 0,06 saniye farkla. Olayın tur kimliğini taşıyıp taşımadığı kanıtlanmadı; kod iki durumu da işler. Proje sahibi ekrandaki sonucu denediğini bildirdi; onaylı bir kesintinin kaydı henüz yok ([BACKLOG.md](BACKLOG.md) LV-1) |
| `SubagentStart`, `SubagentStop` | Alt ajan açılır ve kapanır. Ana oturumun bitişi sayılmaz | VS Code paneli için açık (sürüm 4). Kullanıcının açık onayıyla etkinleşir, eski onaylar genişlemez | Olaylar canlı geldi (codex-cli 0.179.0, 23 Aralık 2026): iki turda 4 alt ajan, 4 başlangıç ve 4 bitiş, ana oturum kimliği altında. Bitişler Codex'in kendi kaydındaki saatlerle eşleşti; başlangıçlar denetim kaydında ayrı tür olmadığı için sayım ve saatle çıkarıldı. Üçüncü turda (14:57) iki bitişten biri Klauvie'ye ulaşmadı. O bitişte Codex 2,02 saniye bekledi; bu, hook'un o günkü 2 saniyelik sınırıdır (diğer alt ajan bitişlerinde 1,1–1,6 saniye). Codex zaman aşımını ayrıca kaydetmediği için neden süreden çıkarıldı. Sınır 10 saniyeye çıkarıldı; canlı doğrulaması onarımdan sonra yapılacak. Ekranda açılıp kapanma denenmedi. Codex alt ajan takibinin kalan işleri sahip kararıyla ertelendi ([BACKLOG.md](BACKLOG.md)) |

`turn_id` artık Codex için opak `TurnId` olarak taşınır. Böylece kalıcı dikkat turu ve aynı tur `Stop` kuralı Codex'e de uygulanır. Ham komut, araç girdisi ve son asistan mesajı taşınmaz.

**Sorunun yanıtlanması (KL-016).** Claude, `AskUserQuestion` aracını yanıt gelince tamamlar. Ana turun `PostToolUse(AskUserQuestion)` olayı bu yüzden `QuestionAnswered` olur ve aynı turun tek açık sorusunu kapatır; bildirim üretmez. Yeni bir yetenek değildir: aynı aracın ikinci ucudur, `ClaudeAskUserQuestion` onayı altındadır ve sözleşme sürümü değişmedi. Yanıtın metni taşınmaz. Dayanak: hook belgesi (`PostToolUse` araç başarıyla tamamlanınca çalışır) ve yerel denetim kaydının üst verisi; sorudan sonraki araç olayı Claude'da kullanıcının yanıt süresi kadar (12–150 sn), Codex'te yaklaşık 1,2 sn sonra geldi. Codex'in `request_user_input_async` aracı yanıtı beklemediği için onun `PostToolUse` olayı yanıt sayılmaz.

**Yalnız Stop onaylı Codex.** Kullanıcının Codex PanelTrust onayı yalnızca `Stop`u kapsıyorsa `request_user_input` sorusu yalnızca gözlenir (`evidence = ObservedOnly`), P1 bildirim ve popup üretmez; turun `Stop`u canlı doğrulanmış bir P2 `ReadyToReview` olarak gelir. Bu tasarlanmış güvenli davranıştır (KL-012 canlı testinde kanıtlandı, içerik içermeyen üst veriyle). Soruların P1 olması için kullanıcı Entegrasyonlar ekranında "Codex soruları" yeteneğini kendisi açmalıdır; onay hiçbir zaman otomatik genişlemez. Regresyon testi: `crates/klauvie-integrations/tests/receiver.rs::codex_panel_question_needs_its_own_approval_and_a_stop_alone_is_p2`.

## Bildirim içeriği (KL-010)

Kaynak: sağlayıcıların hook giriş şemaları (Claude Code `AskUserQuestion` ve `PermissionRequest`, Codex 0.177.3 `request_user_input`). İçerik çıkarımı bu şemalara dayanır, canlı yakalanmış payload ile henüz doğrulanmadı. Şemada olmayan alan tahmin edilmez. İçerik yoksa, eksikse veya doğrulamadan geçmezse bildirim genel metniyle gösterilir.

| Olay | Gösterilen içerik | Durum |
| --- | --- | --- |
| Claude `PreToolUse(AskUserQuestion)` | En çok 4 soru: başlık, soru metni, en çok 4 seçenek (etiket ve açıklama), çoklu seçim bilgisi | Şemaya dayalı, canlı doğrulama bekliyor |
| Codex `PreToolUse(request_user_input / request_user_input_async)` | En çok 4 soru: başlık, soru metni, seçenek etiketi ve açıklaması. Şemada çoklu seçim alanı yok, gösterilmez | Şemaya dayalı, canlı doğrulama bekliyor |
| Claude `PermissionRequest` | Araç adı, işlem türü (komut, dosya düzenleme, dosya okuma, arama, diğer) ve sınırlı özet: Bash için program adı ve gizli değerleri maskelenmiş açıklama, dosya araçları için yalnız dosya adı | Şemaya dayalı, canlı doğrulama bekliyor |
| Codex `PermissionRequest` | İçerik yok | Üretim sözleşmesinde kapalı kalır |
| `Elicitation`, `Notification` | İçerik yok | Genel metin |

Ham komut satırı, dosya içeriği, tam yol, ortam değişkenleri ve ham payload saklanmaz. Gizli değer gibi görünen kelimeler `•••` ile değiştirilir. İçerik yalnızca okunur gösterilir: Klauvie soruya yanıt vermez, izni onaylamaz. Sağlayıcıdan gelen metin çevrilmez.


## Yetenek matrisi (KL-014G.2)

Bu matris kaynakları belge okumasına ve fixture testlerine dayanır. "Canlı" sütunu yalnızca gerçek panelde görülmüş olanı işaretler.

| Yetenek | Claude Code | Codex | Canlı |
| --- | --- | --- | --- |
| `Stop` → incelemeye hazır | Var | Var | Doğrulandı (iki sağlayıcı) |
| Arka plan görevleri (`background_tasks`) | `Stop`/`SubagentStop` yükünde. Yalnızca görev kaydına ulaşılabildiğinde gelir; yoksa kapsam bilinmez | Yok | Claude: boş liste canlı geldi (23 Aralık 2026); yarıda kesilmiş turun açık izni yeni turun `Stop`uyla kapandı. `shell` ve `subagent` girişleri Claude Code 2.1.358 ile görüldü (26 Aralık 2026): komut veya ajan sürerken gelen her ara `Stop` onu listeler, iş bitince yeni bir tur açılır ve o turun `Stop`u listeyi boş gönderir. `monitor`, `workflow` ve MCP girişleri canlı görülmedi |
| Son mesaj (`last_assistant_message`) | `Stop` yükünde. Klauvie yalnızca arka planda iş sürerken sonundaki soru işaretine bakar; metin hook programından çıkmaz | Kullanılmaz | Claude Code 2.1.358 olaylarıyla doğrulandı (26 Aralık 2026, sahte model yanıtı): komut ve ajan sürerken soru bir bildirim, işin bitişi bir bildirim verdi |
| Alt ajan kimliği (`agent_id`, `agent_type`) | Alt ajan içinde tetiklenen hook'larda | Alt ajan hook'ları ana oturum kimliğini kullanır | Claude: doğrulandı (17 Aralık 2026). Codex: kimlikli başlangıç ve bitişler canlı geldi (23 Aralık 2026) |
| SubagentStart/Stop, SessionEnd, Interrupt hook'ları | Kurulu | Kurulu, Codex'in kendi hook güvenini bekler | Claude SubagentStart/Stop ve SessionEnd canlı geldi (28 SessionEnd, 17-23 Aralık 2026). Codex SubagentStart/Stop canlı geldi (23 Aralık 2026). Interrupt iki sağlayıcıda da canlı geldi: Claude 20 Aralık 2026 (sohbetteki "interrupted by user" kaydından 0,56 saniye sonra), Codex 23 Aralık 2026. Codex SessionEnd canlı geldi (23 Aralık 2026), onaylı etkisi denenmedi |
| `StopFailure` (rate_limit, billing_error ...) | Var, yalnızca gözlenir (PanelCapability değil) | Yok | Yalnızca fixture. Gerçek limit token harcamamak için tetiklenmedi |
| Kullanım limiti | Kurulu eklentinin `claude.exe` programına Agent SDK'nın deneysel `get_usage` isteği (yalnızca kişisel derlemede, kullanıcı açar); Klauvie eklentisinin `session.measure` olayı (onayla eklenir, VS Code ve terminal); ya da statusLine `rate_limits` (onayla kurulur, yalnızca terminal oturumları) | App Server `account/rateLimits/read` ([belge](https://learn.chatgpt.com/docs/app-server.md)); kurulu eklentinin `codex.exe` programı kısa süreliğine açılıp kapanır | Claude `get_usage`: gerçek uygulamada doğrulandı (Claude Code 2.1.355, 23 Aralık 2026; maliyet 0, model isteği yok). Sunucuya ulaşılamazsa program eski değeri tekrarlar; Klauvie bunu alınma zamanından anlar. statusLine: iki kabukta süreç testiyle doğrulandı, canlı oturum bekliyor. Codex: gerçek uygulamada doğrulandı (codex-cli 0.179.0, 23 Aralık 2026) |
| Oturum başlığı | VS Code'da Klauvie Bridge ([`claude agents --json`](https://code.claude.com/docs/en/agent-view) → `name`, yalnızca açık sohbetler); terminalde statusLine `session_name` | App Server `thread/read` → `name`; `preview` (istem metni) okunurken atılır | İki sağlayıcı da gerçek uygulamada doğrulandı (23 Aralık 2026). SDK'sız Claude yolu kurulu Claude Code 2.1.358 ile doğrulandı (25 Aralık 2026). statusLine yolu canlı terminal oturumu bekliyor |
| Oturuma git | `vscode://anthropic.claude-code/open?session=`; pencere ve sohbet önce Klauvie Bridge ile doğrulanır. Kapalı sohbet açılmaz | `vscode://openai.chatgpt/local/<kimlik>`; resmi belgesi bulunamadı, kurulu eklentinin incelenmesine dayanır | Claude: gerçek VS Code pencerelerinde doğrulandı (23 Aralık 2026; test sohbetleri yapaydı). Codex: sahip gerçek sohbetlerinde doğruladı (23 Aralık 2026) |
| İlk çalışma klasörü = proje | Var (DEC-025) | Var | Fixture |

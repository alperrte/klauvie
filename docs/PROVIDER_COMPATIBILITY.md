# KL-004 · Sağlayıcı uyumluluğu

KL-005E’de sentetik hook süreçleriyle Windows IPC → coordinator → SQLite → ACK hattı doğrulandı. KL-005 son kabulünde Claude Code ve Codex VS Code panellerinden gerçek `Stop` olaylarıyla kalıcı hat ayrıca doğrulandı. Permission ve question için yeni canlı kanıt oluşmadı.

## KL-005 · Son kabul testi

| Gerçek panel | Test ortamı | Stop, IPC ve ACK | SQLite ve yeniden açılış |
| --- | --- | --- | --- |
| Claude Code VS Code | Mevcut VS Code profili, ayrı TEMP workspace ve projeye özel Stop | VERIFIED · Workspace ve oturum eşleşti, `LiveVerified`, `Durable` ACK | Tek P2 commit edildi. Aynı oturum `LastKnown` olarak döndü. Bekleyen P2 korundu, canlı kuyruğa tekrar eklenmedi. |
| Codex VS Code | Önceden hazırlanmış izole VS Code profili ve geçici `CODEX_HOME` | VERIFIED · Workspace ve oturum eşleşti, `LiveVerified`, `Durable` ACK | Tek P2 commit edildi. Aynı oturum `LastKnown` olarak döndü. Bekleyen P2 korundu, canlı kuyruğa tekrar eklenmedi. |

Normal VS Code profilindeki Codex TEMP projesi VS Code’da güvenilir görünmesine rağmen Codex panelinin Hooks listesinde proje kaydı görünmedi. Normal Codex yapılandırması değiştirilmeden izole kullanıcı hook’una dönüldü. Test harness’i `panel-validation` özelliği ile derlenir. Ayrı Windows IPC kapsamı ve TEMP veritabanı kullanır. Forwarder yalnızca hedef TEMP workspace’ten gelen `Stop` için çalışır. Çıktılar ham oturum kimliği veya konuşma içeriği yerine eşleşme ve ACK durumlarını içerir.

GitHub Actions Windows ve Ubuntu kalite işleri KL-005E kabul SHA’sında geçti. [Çalışma 47598283472](https://github.com/alperrte/klauvie/actions/runs/47598283472)

**VERIFIED** yalıtılmış canlı denemede alındığı gözlenen yeteneği belirtir. **DOCUMENTED** sağlayıcının belgelediği sözleşmeyi, **PENDING MANUAL VERIFICATION** bu kuruluma özgü canlı testin beklediğini, **UNKNOWN** yeterli kanıt olmadığını ve **UNSUPPORTED** belirtilen taşımanın bu mekanizmayı sunmadığını belirtir. **NOT VERIFIED** canlı denemede beklenen davranışın gözlenmediğini belirtir. Otomatik fixture testleriyle gerçek panel teslimi ayrı doğrulanır.

| Olay veya yetenek | Claude CLI | Claude VS Code | Codex CLI | Codex VS Code |
| --- | --- | --- | --- | --- |
| `Stop`, oturum kimliği ve çalışma dizini | DOCUMENTED | VERIFIED, KL-002 | DOCUMENTED | VERIFIED, KL-002 |
| `UserPromptSubmit`, `PreToolUse`, `PostToolUse` | DOCUMENTED | PENDING MANUAL VERIFICATION | DOCUMENTED | PENDING MANUAL VERIFICATION |
| `PermissionRequest` | DOCUMENTED | PENDING MANUAL VERIFICATION | DOCUMENTED, kapsanan onay yolları | PENDING MANUAL VERIFICATION |
| Claude `Notification`, `Elicitation`, `ElicitationResult` | DOCUMENTED | PENDING MANUAL VERIFICATION | UNSUPPORTED, bu Claude hook adları | UNSUPPORTED, bu Claude hook adları |
| Soru sinyali | DOCUMENTED, Claude `AskUserQuestion` araç çağrısı ve MCP elicitation | PENDING MANUAL VERIFICATION | DOCUMENTED, App Server istemci isteği. Genel soru hook’u UNKNOWN | UNKNOWN, mevcut panelin isteğine erişim |
| `SessionStart`, `SessionEnd`, resume | DOCUMENTED, `SessionStart` tetikleyicilerine bağlı | PENDING MANUAL VERIFICATION | DOCUMENTED, `SessionStart` ve `SessionEnd` | PENDING MANUAL VERIFICATION |
| `StopFailure` ve hız limiti | DOCUMENTED, Claude `rate_limit` | PENDING MANUAL VERIFICATION | UNSUPPORTED, bu Claude hook adı. Limit sinyali UNKNOWN | UNKNOWN |
| `PostModelRequest`, `Interrupt` | UNSUPPORTED, bu Codex hook adları | UNSUPPORTED, bu Codex hook adları | DOCUMENTED | PENDING MANUAL VERIFICATION |
| Aynı workspace ve yapılandırmada iki sohbet | UNKNOWN | PENDING MANUAL VERIFICATION | UNKNOWN | VERIFIED |
| Otomatik pencereye yönlendirme | UNKNOWN | UNKNOWN | UNKNOWN | UNKNOWN |
| KL-004 forwarder alıcı kapalıyken | PENDING MANUAL VERIFICATION | PENDING MANUAL VERIFICATION | PENDING MANUAL VERIFICATION | PENDING MANUAL VERIFICATION |
| KL-004 ile canlı `Stop` teslimi | PENDING MANUAL VERIFICATION | VERIFIED | PENDING MANUAL VERIFICATION | VERIFIED, izole Windows paneli ve aynı Windows kullanıcı bağlamında alıcı |
| KL-004 ile `Write`, izin ve `AskUserQuestion` teslimi | PENDING MANUAL VERIFICATION | VERIFIED, KL-004 ve T2b.1 | PENDING MANUAL VERIFICATION | PENDING MANUAL VERIFICATION |
| Yeni politika ile P1/P2 bildirimleri | PENDING MANUAL VERIFICATION | VERIFIED üretim, T2b.1. `AskUserQuestion` akışında aynı müdahale için çift P1 | PENDING MANUAL VERIFICATION | VERIFIED, yalnızca `Stop` için P2, T2b.1 |
| Müdahale çözüldükten sonra durum yaşam döngüsü | PENDING MANUAL VERIFICATION | NOT VERIFIED, T2b.1. `NeedsAttention` kalıcı kaldı | PENDING MANUAL VERIFICATION | VERIFIED, yalnızca `Stop` → `ReadyToReview`, T2b.1 |

Claude `AskUserQuestion` araç öncesi çağrıyı, `Elicitation` MCP isteğini ve `Notification` belirli gecikmeli bildirimleri temsil eder. Her biri ayrı bir sinyaldir. Codex App Server, bağlı istemciye `item/tool/requestUserInput` gönderir. Bu sözleşme başka bir VS Code istemcisinin akışına erişim sağlamaz. Codex komut hook referansında genel soru bekleme olayı listelenmiyor. Shell komutları ve dosya değişiklikleri için belgelenen `PermissionRequest` kapsamı, genel kullanıcı girdisi kapsamından ayrıdır. [Claude hook referansı](https://code.claude.com/docs/en/hooks) · [Codex hook referansı](https://learn.chatgpt.com/docs/hooks) · [Codex App Server](https://learn.chatgpt.com/docs/app-server#server-requests)

Otomatik ayrıştırma testleri sentetik fixture kullanır. Kimlik ve bildirilen çalışma dizini sınırlandırılır, bilinmeyen araç adı sabit bir kategoriye düşer. Ham konuşma, kaynak, araç argümanı ve araç çıktısı saklanmaz. Tool-use ID ve turn ID güvenilir olay kimliği veya sıra olarak kullanılmaz.

## KL-004 canlı panel sonuçları

Claude Code VS Code testlerinde her senaryo bir oturuma ulaştı. Basit yanıtta iki, dosya yazma ve izin senaryosunda beş, `AskUserQuestion` senaryosunda altı kayıt alındı. Her senaryoda bir tamamlanma bildirimi ve sıfır taşıma hatası görüldü. Test anındaki politika yalnızca `Stop` için bildirim üretiyordu. Canlı bulgular `FileEdit(Write)`, izin ve soru sınıflandırmalarının teslimini de doğruluyor. Yeni P1 politikasının canlı sonucu bekliyor.

`AskUserQuestion` senaryosunda bir soru ve iki izin gözlemi geldi. Claude, `PermissionRequest` ile izin isteme aşamasını ve `Notification(permission_prompt)` ile gecikmeli bildirimi raporlayabilir. İzin payload’ında `tool_use_id` bulunmadığı belgeleniyor. Bu test özetinden iki izin gözleminin kaynak hook’ları veya tek bir isteğe ait olup olmadığı belirlenemedi. Yeni politika yalnızca açık `PermissionRequest` sinyalini P1 için kabul eder. Gecikmeli bildirim gözlem olarak kalır. Ayrı `PermissionRequest` olayları ortak güvenilir kimlik olmadan korunur. [Claude PermissionRequest](https://code.claude.com/docs/en/hooks#permissionrequest) · [Claude Notification](https://code.claude.com/docs/en/hooks#notification)

Codex testinde geçici kullanıcı kaynağındaki kayıtlar panelde göründü. İlk denemede manuel Trust sonrasında alıcı sıfır kayıt gösterdi. Aynı geçici `hooks.json` dosyasındaki eski komutun PowerShell ayrıştırıcısında hata verdiği yerelde tekrarlandı. Uçtan uca regresyon testi eski çağrının başarısız olduğunu, yeni çağrının hem PowerShell hem `cmd.exe` üzerinden gerçek forwarder’a ve kimlik doğrulamalı ACK’e ulaştığını gösteriyor. İlk denemede hook’un çalıştırılıp çalıştırılmadığı kesinleşmedi. [Codex hook keşfi ve Trust](https://learn.chatgpt.com/docs/hooks#review-and-trust-hooks) · [Codex Windows komut çalıştırıcısı](https://github.com/openai/codex/blob/main/codex-rs/hooks/src/engine/command_runner.rs)

Onarımdan sonraki ilk canlı denemede alıcı farklı bir Windows kullanıcı hesabında çalıştığı için erişim sorunu vardı. Aynı sentetik komutla bu bağlamda `unavailable`, panelin hesabında `accepted` görüldü. 6 Aralık 2026’da alıcı panelin hesabında başlatıldı. Kullanıcının tek mesajıyla bir oturuma iki gerçek kayıt ulaştı. İlk kayıt `Activity(Other)`, ikinci kayıt `Stop` idi. Alıcı `configuration_matches=true`, `workspace_present=true`, `unassociated=0` ve `transport_errors=0` bildirdi. Alıcı gözlem modunda çalıştığı için bildirim sayısı sıfırdı. Bu deneme çalışma dizini alanının geldiğini doğruladı. Dizinin tam değeri rapora alınmadı.

## T2b.1 · Claude VS Code canlı doğrulaması

İzole Claude VS Code profilinde, release forwarder ve `panel_receiver --trust-claude-panel` ile üç senaryo çalıştırıldı (9 Aralık 2026). Toplam 12 olay, 6 bildirim ve 0 taşıma hatası alındı. Sonuçlar üç boyutta ayrı değerlendirilir:

| Boyut | Sonuç | Gözlem |
| --- | --- | --- |
| Sinyal teslimi ve normalizasyon | VERIFIED | `Stop`, `Write` etkinliği, `PermissionRequest` ve `AskUserQuestion` alıcıya ulaştı ve beklenen türlere normalize edildi. Taşıma hatası yok. |
| Bildirim üretimi | VERIFIED üretim, kusurlu eşleme (ilk test) | P1 ve P2 bildirimleri üretildi. `AskUserQuestion` akışında aynı kullanıcı müdahalesi için hem soru hem izin P1'i oluştu. Düzeltme sonrası durum aşağıdaki "Düzeltme sonrası canlı doğrulama" bölümündedir. |
| Durum yaşam döngüsü | NOT VERIFIED (ilk test) | İzin onaylandıktan, `Write` etkinliği ve `Stop` geldikten sonra durum `NeedsAttention(Permission)` kaldı. Soru cevaplandıktan, `AskUserQuestion` etkinliği ve `Stop` geldikten sonra durum `NeedsAttention(Question)` kaldı. Beklenen son durum `ReadyToReview` idi. Düzeltme sonrası VERIFIED, aşağıya bakın. |

Yaşam döngüsü sonucu mevcut state machine kuralının doğrudan sonucudur. Claude hook girdisi güvenilir sıra veya zaman damgası taşımaz, bu yüzden olaylar `Unsequenced` işlenir. Sırası belirsiz `Stop` veya etkinlik bekleyen müdahaleyi temizlemez (aşağıdaki tablo). Kural güvenli taraftadır, ancak cevaplanmış her müdahale kalıcı olarak "Bekleyen" görünür. Bu nedenle ilk testten sonra bu yetenekler production sözleşmesine alınmadı. Düzeltme ve ikinci canlı test sonrası durum aşağıdadır.

Belgelenmiş hook girdisinin sınırları [Claude hook referansı](https://code.claude.com/docs/en/hooks):

- İzin diyaloğu onaylandığında veya reddedildiğinde çalışan bir hook yok. `PermissionDenied` yalnızca otomatik mod sınıflandırıcısının reddinde çalışır.
- `PermissionRequest` girdisinde `tool_use_id` yok. `PreToolUse`, `PostToolUse` ve `PostToolUseFailure` bu alanı taşır.
- Hiçbir hook girdisinde sıra numarası veya zaman damgası yok. Aynı olaydaki hook'lar paralel çalışır, ayrı süreçlerin alıcıya varış sırası garanti değildir.
- Ortak alan `prompt_id` turu tanımlayan opak bir kimliktir. Adaptör bu alanı artık opak `TurnId` olarak taşır (yalnızca Claude, yalnızca gruplama, sıralama değil). Canlı varlığı ve tutarlılığı ikinci testte doğrulandı.
- Belge, `AskUserQuestion` için ayrıca `PermissionRequest` çalıştığını söylemiyor. Canlı testte bu çift sinyal gözlendi ve artık ikinci P1 üretmeden yalnızca etkinlik olarak işleniyor.

Çift P1 ve yaşam döngüsü için asgari düzeltme sahip onayıyla uygulandı: `PermissionRequest(AskUserQuestion)` yalnızca etkinlik sayılır, bekleyen müdahale yalnızca dikkati açan turla aynı `prompt_id` turunun `Stop` olayıyla kapanır. Eksik veya eşleşmeyen tur durumu kilitli bırakır. Sırası belirsiz `Stop` koşulsuz temizlemez.

#### Düzeltme sonrası canlı doğrulama (Claude VS Code, 10 Aralık 2026)

İzole profil, release forwarder ve `panel_receiver --trust-claude-panel` ile iki ayrı oturum (izin ve `AskUserQuestion`) denendi. 10 kayıt, 4 bildirim, 0 taşıma hatası.

| Boyut | Sonuç | Gözlem |
| --- | --- | --- |
| Bağımsız izin isteği | VERIFIED | `Write` izin isteği tek `Attention(Permission)` ve tek P1 üretti. Onaydan sonra `Stop` ile durum `ReadyToReview`, P2 üretildi. |
| `AskUserQuestion` çift P1 | VERIFIED çözüldü | Tek `Attention(Question)` P1. İlişkili `PermissionRequest` iki etkinlik olarak işlendi, ikinci P1 yok. `Stop` sonrası `ReadyToReview`. |
| Durum yaşam döngüsü (aynı tur `Stop`) | VERIFIED | İki oturumda da `Stop` sonrası durum `NeedsAttention` kalmadı. `prompt_id` alındı ve eşleşti. |

Sınırlar: tur ortasında onay sonrası dikkat kapanmaz, kesilen turda `Stop` çalışmaz ve dikkat kalır, eşleşme durumu kalıcı değildir. Ayrıntılar DESKTOP.md backlog bölümündedir. Sözleşme sürümü 2 bu sonuca dayanır. Codex için yalnızca `Stop` ve P2 doğrulanmıştır, Codex P1 doğrulanmış sayılmaz.

Örnek alıcının `verified_this_run=false` çıktısı bir doğrulama hatası değildir. Bu alan yalnızca kalıcı coordinator yolunda dolar. Örnek alıcı bellek içi `EventReceiver` yolunu kullanır. Bildirimlerin üretilmiş olması olayların `LiveVerified` kanıtla işlendiğini gösterir.

### Codex VS Code (T2b.1, 10 Aralık 2026)

İzole Codex yapılandırmasında `panel_receiver` örneği `--trust-stop` ile 120 saniye dinledi. Kullanıcı yeni sohbette kısa bir mesaj gönderdi. Sonuç:

| Boyut | Sonuç | Gözlem |
| --- | --- | --- |
| Sinyal teslimi | VERIFIED | Bir oturuma 2 kayıt ulaştı: `UserPromptSubmit` (`Activity(Other)`) ve `Stop`. `configuration_matches=true`, `workspace_present=true`, `unassociated=0`, `transport_errors=0`. |
| Bildirim üretimi | VERIFIED | `Stop` için tek P2 `ReadyToReview` bildirimi. `UserPromptSubmit` etkinliği bildirim üretmedi. |
| Durum yaşam döngüsü | VERIFIED, yalnızca `Stop` | Son durum `ReadyToReview`. Codex'te P1 (`PermissionRequest`, soru) bu testte denenmedi. P1 doğrulanmış sayılmaz ve PENDING kalır. |

Bu sonuç Codex'te yalnızca `Stop` yeteneğini kapsar. `verified_this_run=false` açıklaması Claude bölümündekiyle aynıdır. İzole VS Code penceresi ilk denemede görünmedi. Bu bir Klauvie veya hook sorunu değildi, test ortamı açılış sorunuydu ve ayrıca kayda alınmadı.

## Durum ve bildirim sözleşmesi

Adaptör sınıflandırmayı ve yerel alınma zamanını `NormalizedEvent` olarak aktarır. Registry’nin `ingest_with_evidence` API’si teslim sonucu ile varsa bildirim olayını ayrı taşır. Çağıran, yalnızca izole panel yüzeyine ayrılmış ve canlı sınanmış yapılandırmanın sağlayıcısını, kimliğini ve onaylı `PanelCapability` değerlerini `PanelTrust` ile bildirir. Gelen yapılandırma kimliği eşleştirme verisidir. Kaynak paneli doğrulayan kriptografik kanıt değildir. Eşleşmeyen, onaysız veya desteklenmeyen sinyaller geçmişe alınabilir. Aktif duruma veya bildirime dönüşmez.

Bu tablodaki doğrulama seviyesi, kullanıcı güveni ve bağlantı sağlığı birbirinden bağımsızdır. Kullanıcı onayı bir yeteneği VERIFIED yapmaz. Masaüstü uygulamasının production'da hangi yetenekleri kabul ettiği [DESKTOP.md](DESKTOP.md) belgesindeki yetenek sözleşmesinde tanımlıdır.

| Güvenilir ve uygulanabilir sinyal | Sonuç |
| --- | --- |
| `Stop` | P2 olayı. Uygun sırada `ReadyToReview` durumuna geçer. Sırası belirsizse bekleyen müdahale durumu korunur. |
| Araç veya tur aktivitesi | Son aktivite ve kategori güncellenir. Uygun sırada `ActivityObserved` olabilir. P3 sessizdir. |
| Soru veya izin | `NeedsAttention` ve ayrı P1 olayı. Sırası belirsiz `Stop`, bekleyen müdahaleyi temizlemez. |
| Sırası eski olay | Alım geçmişine alınabilir. Güncel durum ve bildirim etkilenmez. |

Bildirim kimliği alım sırasıyla izlenebilir. Farklı önemli olaylar zaman yakınlığına bakılarak birleştirilmez. Registry yalnızca tutulan geçmiş ve güvenilir sağlayıcı olay kimliğiyle tekrar ayıklar. Bildirim okuma bilgisi agent durumundan bağımsızdır. Kalıcı bildirim geçmişi KL-005 kapsamındadır.

## Manuel panel senaryoları

Her sağlayıcı için ayrı geçici workspace, sağlayıcı dizini ve VS Code kullanıcı veri, paylaşım ve uzantı dizinleri açın. Yerel uzantı sürümünü, gerçekten kullanılan geçici ayar yolunu ve onaylanan hook’u panelden doğrulayın. İhtiyaç varsa giriş kullanıcı tarafından normal akışla yapılır. Kimlik bilgilerini kopyalamayın. İşlemleri yalnızca test alanında ve açık onayla yapın. Önceki canlı kurulum ve doğrulama adımları spike raporunda yer alır. [KL-002 canlı kanıtı](../spikes/agent-compatibility/COMPATIBILITY_REPORT.md)

Geçici yapılandırmanın kimliğini `Configuration::wire_id` verir. Onaylı `HookPlan` bunu hook komutuna ekler. Örnek alıcı 45 saniye dinler. `--seconds 1..120` ile süre seçilebilir. Çıktı geçici oturum numaralarını, son oturum durumunu, olay türlerini, yerel alım sırasını, yapılandırma eşleşmesini ve varsa bildirim önceliğini verir. Varsayılan politika yalnızca gözlem yapar. Daha önce canlı sınanmış ve sadece ilgili Claude paneline ayrılmış yapılandırmada `--trust-claude-panel` ile `Stop`, `Write`, `PermissionRequest` ve `PreToolUse(AskUserQuestion)` bildirim politikasına açıkça alınabilir. Deneme dizini temp kökü altında olmalıdır.

### Codex için tek turluk tekrar

1. `cargo build --release --locked -p klauvie-hook` ile forwarder’ı derleyin. Yalnızca önceki izole `%TEMP%\klauvie-kl004-codex\codex-config\hooks.json` üzerinde, mevcut `HookPlan` kurulum adımını `Action::Repair` ve yeni executable ile çalıştırın. Değişen komut Codex Trust kaydını yeniden incelemeye açar.
2. İzole panelin **Hooks** ekranında kaynak dosyasının bu geçici dosya olduğunu ve `Stop` için **Trusted** ile etkin toggle’ın ikisini de doğrulayın. Gerekirse yalnızca test penceresini yeniden yükleyin. Ardından yeni yerel sohbet açın. Yeniden yükleme ayrı bir teşhis adımıdır. Trust için genel bir reload zorunluluğu doğrulanmadı.
3. Alıcıyı panelle aynı Windows kullanıcı ve logon bağlamında başlatın. Hazır mesajını görünce panelden bir kez kısa yanıt isteyin.

   ```powershell
   cargo run -p klauvie-integrations --example panel_receiver --locked -- codex (Join-Path $env:TEMP 'klauvie-kl004-codex/codex-config') user --seconds 45
   ```

4. `Stop`, `configuration_matches=true`, `workspace_present=true` ve sıfır taşıma hatası teslimi doğrular. Tek turda `UserPromptSubmit` aktivitesi de gelebilir. Sonuç yine sıfırsa yeni mesaj göndermeden önce o tura ait hook çalışma durumu ve açık hata varsa hata kodunu inceleyin. İzole süreçte `KLAUVIE_HOOK_DIAGNOSTICS=1` isteğe bağlıdır. Forwarder yalnızca bir sabit stderr sonucu yazar, örneğin `invalid_input`, `unavailable` ya da `accepted`. Panelin gizlediği stderr için yokluğu çalıştırılmama kanıtı saymayın.

1. Yeni panel sohbeti açın ve kısa bir mesaj gönderin. Başlangıç, mesaj ve yanıt tamamlanma olaylarını ayrı ölçün.
2. Boş bir örnek dosyayı okuyun, yalnızca bu fixture üzerinde düzenleme yapın ve zararsız bir araç çalıştırın. Önce/sonra olayları ve araç kategorilerini karşılaştırın.
3. Mevcut politikayla izin isteyen zararsız bir test işlemi seçin. Gerçek izin diyaloğunun göründüğü zamanı ve hook gözlemini kaydedin. Kararı kullanıcı verir.
4. Kullanıcıdan iki seçenek arasında seçim isteyen bir panel girdisi oluşturun. Claude soru aracı ve MCP elicitation vakalarını ayrı ölçün. Codex’te yalnızca panel gerçekten bekliyorsa ilişkilendirilebilir bir hook arayın. Olay yoksa UNKNOWN olarak bırakın.
5. Aynı workspace’te iki yeni sohbet açın. Önce sırayla, sonra birbirine yakın zamanda yanıt tamamlatın. Ortak yapılandırma ile yeniden deneyin ve oturum ayrımını doğrulayın.
6. Yalnızca izole test alıcısını kapatıp bir turu daha tamamlatın. Yanıt, izin akışı, bekleme süresi ve çıktı davranışını gözlemleyin. Kayıtları sentetik sonuçlardan ayrı raporlayın.
7. Sadece test pencerelerini ve erişilebilir test dosyalarını temizleyin. Ham session ID, prompt, kaynak, konuşma veya anahtar yerine sayıları ve oturumlar arası eşleşme sonucunu kaydedin.

# KL-004 · Sağlayıcı uyumluluğu

**VERIFIED** önceki yalıtılmış canlı denemede alındığı gözlenen yeteneği belirtir. **DOCUMENTED** sağlayıcının belgelediği sözleşmeyi, **PENDING MANUAL VERIFICATION** bu kuruluma özgü canlı testin beklediğini, **UNKNOWN** yeterli kanıt olmadığını ve **UNSUPPORTED** belirtilen taşımanın bu mekanizmayı sunmadığını belirtir. Parser fixture’ları yalnızca yerel ayrıştırmayı doğrular. Önceki canlı sonuçlar yeni forwarder yolunu kapsamaz.

| Olay veya yetenek | Claude CLI | Claude VS Code | Codex CLI | Codex VS Code |
| --- | --- | --- | --- | --- |
| `Stop`, oturum kimliği ve çalışma dizini | DOCUMENTED | VERIFIED | DOCUMENTED | VERIFIED |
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

Claude `AskUserQuestion` araç öncesi çağrıyı, `Elicitation` MCP isteğini ve `Notification` belirli gecikmeli bildirimleri temsil eder. Her biri ayrı bir sinyaldir. Codex App Server, bağlı istemciye `item/tool/requestUserInput` gönderir. Bu sözleşme başka bir VS Code istemcisinin akışına erişim sağlamaz. Codex komut hook referansında genel soru bekleme olayı listelenmiyor. Shell komutları ve dosya değişiklikleri için belgelenen `PermissionRequest` kapsamı, genel kullanıcı girdisi kapsamından ayrıdır. [Claude hook referansı](https://code.claude.com/docs/en/hooks) · [Codex hook referansı](https://learn.chatgpt.com/docs/hooks) · [Codex App Server](https://learn.chatgpt.com/docs/app-server#server-requests)

Otomatik ayrıştırma testleri sentetik fixture kullanır. Kimlik ve bildirilen çalışma dizini sınırlandırılır, bilinmeyen araç adı sabit bir kategoriye düşer. Ham konuşma, kaynak, araç argümanı ve araç çıktısı saklanmaz. Tool-use ID ve turn ID güvenilir olay kimliği veya sıra olarak kullanılmaz.

## Durum ve bildirim sözleşmesi

Adaptör sınıflandırmayı ve yerel alınma zamanını `NormalizedEvent` olarak aktarır. Registry’nin `ingest_with_evidence` API’si teslim sonucu ile varsa bildirim olayını ayrı taşır. Canlı kanıt kararı alıcıya aittir. Doğrulanmamış çalışma ve müdahale sinyalleri geçmişe alınabilir. Üretim politikası bunları aktif duruma veya bildirime dönüştürmez.

| Güvenilir ve uygulanabilir sinyal | Sonuç |
| --- | --- |
| `Stop` | `ReadyToReview` ve P2 olayı. Görevin başarıyla tamamlandığına dair hüküm vermez. |
| Araç veya tur aktivitesi | Son aktivite ve kategori güncellenir. Uygun sırada `ActivityObserved` olabilir. P3 sessizdir. |
| Soru veya izin | `NeedsAttention` ve ayrı P1 olayı. Sırası belirsiz `Stop`, bekleyen müdahaleyi temizlemez. |
| Sırası eski olay | Alım geçmişine alınabilir. Güncel durum ve bildirim etkilenmez. |

Bildirim kimliği alım sırasıyla izlenebilir. Farklı önemli olaylar zaman yakınlığına bakılarak birleştirilmez. Registry yalnızca tutulan geçmiş ve güvenilir sağlayıcı olay kimliğiyle tekrar ayıklar. Bildirim okuma bilgisi agent durumundan bağımsızdır. Kalıcı bildirim geçmişi KL-005 kapsamındadır.

## Manuel panel senaryoları

Her sağlayıcı için ayrı geçici workspace, sağlayıcı dizini ve VS Code kullanıcı veri, paylaşım ve uzantı dizinleri açın. Yerel uzantı sürümünü, gerçekten kullanılan geçici ayar yolunu ve onaylanan hook’u panelden doğrulayın. İhtiyaç varsa giriş kullanıcı tarafından normal akışla yapılır. Kimlik bilgilerini kopyalamayın. İşlemleri yalnızca test alanında ve açık onayla yapın. Önceki canlı kurulum ve doğrulama adımları spike raporunda yer alır. [KL-002 canlı kanıtı](../spikes/agent-compatibility/COMPATIBILITY_REPORT.md)

Geçici yapılandırmanın kimliğini `Configuration::wire_id` verir. Onaylı `HookPlan` bunu hook komutuna ekler. Windows’ta `cargo run -p klauvie-integrations --example panel_receiver --locked -- codex <geçici-yapılandırma-dizini> project` komutu alıcıyı iki dakika çalıştırır. Çıktı toplam sayıları, yalnızca o çalıştırma için numaralanmış oturumları, olay türlerini, yerel alım sırasını ve metaverinin bulunup bulunmadığını gösterir. Claude için sağlayıcı argümanı `claude` olur. Deneme dizini temp kökü altında olmalıdır. Doğrulanmış panel yapılandırması yalnızca o yüzeye ayrıldığında kimliği `Stop` güven politikasına alınabilir. Ortak bir panel ve CLI yapılandırmasının kimliği tek başına yüzeyi kanıtlamaz.

1. Yeni panel sohbeti açın ve kısa bir mesaj gönderin. Başlangıç, mesaj ve yanıt tamamlanma olaylarını ayrı ölçün.
2. Boş bir örnek dosyayı okuyun, yalnızca bu fixture üzerinde düzenleme yapın ve zararsız bir araç çalıştırın. Önce/sonra olayları ve araç kategorilerini karşılaştırın.
3. Mevcut politikayla izin isteyen zararsız bir test işlemi seçin. Gerçek izin diyaloğunun göründüğü zamanı ve hook gözlemini kaydedin. Kararı kullanıcı verir.
4. Kullanıcıdan iki seçenek arasında seçim isteyen bir panel girdisi oluşturun. Claude soru aracı ve MCP elicitation vakalarını ayrı ölçün. Codex’te yalnızca panel gerçekten bekliyorsa ilişkilendirilebilir bir hook arayın. Olay yoksa UNKNOWN olarak bırakın.
5. Aynı workspace’te iki yeni sohbet açın. Önce sırayla, sonra birbirine yakın zamanda yanıt tamamlatın. Ortak yapılandırma ile yeniden deneyin ve oturum ayrımını doğrulayın.
6. Yalnızca izole test alıcısını kapatıp bir turu daha tamamlatın. Yanıt, izin akışı, bekleme süresi ve çıktı davranışını gözlemleyin. Kayıtları sentetik sonuçlardan ayrı raporlayın.
7. Sadece test pencerelerini ve erişilebilir test dosyalarını temizleyin. Ham session ID, prompt, kaynak, konuşma veya anahtar yerine sayıları ve oturumlar arası eşleşme sonucunu kaydedin.

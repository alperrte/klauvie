# KL-002 — Windows hook uyumluluk raporu

## Nihai sonuç

Canlı denemeler Windows build **26300** ve VS Code **1.149.0** ortamında izole test pencereleriyle yapıldı. Claude Code uzantısı **2.1.335**, Codex uzantısı **26.1123.101703** idi.

| Canlı deneme | Sonuç |
|---|---|
| KL-002 · Claude Code VS Code | **VERIFIED** · Bir `Stop` olayı. `session_id` geldi ve `cwd` test workspace'iyle eşleşti. |
| KL-002 · Codex VS Code | **VERIFIED** · Bir `Stop` olayı. `session_id`, test workspace'iyle eşleşen `cwd` ve izole yapılandırma doğrulandı. |
| KL-002C · Ayrı `CODEX_HOME` dizinleri | **VERIFIED** · Aynı workspace'te iki sohbet, iki yapılandırma kimliği ve dört `Stop` olayı. İki oturum kimliği ikinci turda korundu. |
| KL-002D · Ortak `CODEX_HOME` | **VERIFIED** · Aynı workspace ve yapılandırma kimliği altında iki ayrı sohbet ve dört `Stop` olayı. İki oturum kimliği ikinci turda korundu. |

## Canlı denemelerin ayrıntıları

### KL-002 · Tek panel

Claude paneli, ayrı VS Code verileri ve geçici `CLAUDE_CONFIG_DIR` ile `KL002-CLAUDE-PANEL` workspace'inde açıldı. Projenin geçici `.claude/settings.local.json` dosyasında yalnızca bir `Stop` komut hook'u vardı. Kullanıcı **Customize → Hooks** ekranında hook'u gördü ve bir test mesajı gönderdi. Yakalayıcı bir `claude / vs_code_panel / stop` kaydı yazdı. `cwd` eşleşmesi Windows sürücü harfinin küçük yazıldığı yol biçimiyle doğrulandı. [Claude VS Code ayarları](https://code.claude.com/docs/en/vs-code) · [Claude hook girdileri](https://code.claude.com/docs/en/hooks#common-input-fields)

Codex paneli, ayrı VS Code verileri ve geçici `CODEX_HOME` ile `KL002-CODEX-PANEL` workspace'inde açıldı. Test `.codex/hooks.json` dosyasında bir `Stop` komut hook'u ve beş saniye zaman aşımı vardı. Panel başlangıçta hook göstermedi. Geçici `config.toml` dosyasına proje güveni ve Git işareti olmayan test klasörü için `project_root_markers = []` eklendikten sonra hook listelendi ve panelden onaylandı. İlk mesajda kayıt alınamadı. Yeni sohbetle tekrarlanan denemede sarmalayıcının başlayıp izolasyon kontrolünden geçtiği ve tam bir `codex / vs_code_panel / stop` kaydı yazdığı görüldü. Komut `stdin` girdisini kullandı ve `{}` döndürdü. `notify` etkinleştirilmedi. [Codex hook kaynakları ve güveni](https://learn.chatgpt.com/docs/hooks#where-codex-looks-for-hooks) · [Codex Stop çıktısı](https://learn.chatgpt.com/docs/hooks#stop) · [Codex proje kökü](https://learn.chatgpt.com/docs/config-file/config-advanced#project-root-detection)

### KL-002C ve KL-002D · Aynı workspace'te iki panel

İki pencere ayrı VS Code kullanıcı veri, paylaşım ve uzantı dizinleriyle aynı test workspace'ini açtı. KL-002C'de iki ayrı Codex dizini, KL-002D'de ortak ve izole bir Codex dizini kullanıldı. Her denemede iki panelin olayları ortak bir havuza yazıldı. Sentetik ön kontroller yapılandırma ve yol eşleşmesi için referans üretti. Canlı kayıt havuzu her deneme başında boştu.

| Deneme | Sıralı gönderimler | Yakın zamanlı gönderimler |
|---|---|---|
| KL-002C | A ve B'den birer kayıt. `session_id` ve yapılandırma kimliği farklı, çalışma dizini aynı. | Aynı iki sohbetten birer kayıt. Yerel kayıtlar **368 ms** arayla yazıldı. İlk iki dosyanın özetleri değişmedi. |
| KL-002D | A ve B'den birer kayıt. `session_id` farklı, yapılandırma kimliği ve çalışma dizini aynı. | Aynı iki sohbetten birer kayıt. Yerel kayıtlar **3.902 ms** arayla yazıldı. İlk iki dosyanın SHA-256 özetleri değişmedi. |

Her denemede dört gönderim dört ayrı kayıt üretti. Bu örneklerde kayıp, fazladan kayıt veya dosya üzerine yazma görülmedi. Zaman farkları yakalayıcının yerel gözlem zamanına aittir. A/B eşleşmesi kullanıcının onayladığı pencere ve sıralı gönderimle kuruldu. KL-002C'de ayrı yapılandırma kimlikleri eşleşmeyi ayrıca destekledi. Gerçek VS Code pencere kimliği ve panel odaklama ayrı entegrasyon gerektirir.

### Global ayar incelemesi ve temizlik

- **KL-002C.** `%USERPROFILE%\.codex\config.toml` metaverisinin değiştiği gözlendi. Dosyanın son yazımı, ilk canlı olaydan yaklaşık 52 saniye önceydi. İlgili zaman aralığındaki Windows Security sorgusu eşleşen olay döndürmedi ve Sysmon günlüğü bulunamadı. Değişikliği yapan süreç belirlenemedi. Önceki içerik özeti veya kopyası bulunmadığından KL-002C öncesi ve sonrası içerik karşılaştırılamadı.
- **KL-002D.** Global Codex dosyası salt okunur olarak incelendi. Ölçülen SHA-256 özeti testin kontrol noktalarında, temizlik öncesinde ve sonrasında başlangıç özetiyle eşleşti.
- **Temizlik.** Yalnızca test pencereleri kapatıldı. Test hook'ları, geçici ayarlar, olay kayıtları ve anahtarlar kaldırıldı. Erişim korumalı `.sandbox-secrets` ve önceki Claude testinin `askpass` kalıntısı geçici alanda bırakıldı. Rapor ham oturum kimliği, konuşma içeriği veya anahtar değeri içermez.

## Özelliklerin kapsamı

**VERIFIED** canlı panel kanıtı, **DOCUMENTED** resmî belge desteği, **UNKNOWN** yeterli canlı kanıt bulunmayan sonuç.

| Özellik | Claude Code VS Code | Codex VS Code |
|---|---|---|
| `Stop`, `session_id`, `cwd` | VERIFIED · Bir canlı olay | VERIFIED · Üç denemede dokuz canlı olay |
| Aynı workspace'te iki sohbet ve kimlik devamlılığı | UNKNOWN | VERIFIED · Hem ayrı hem ortak yapılandırmada |
| `PermissionRequest` teslimi | UNKNOWN · `permission_prompt` da canlı doğrulanmadı | UNKNOWN |
| Panelin kullanıcıdan yanıt beklediğini gösteren olay | UNKNOWN | UNKNOWN |
| Oturum başlangıcı, araç olayları ve sonlanma | UNKNOWN | UNKNOWN |
| Kullanım veya hız limiti | UNKNOWN | UNKNOWN |
| Yakalayıcı çevrimdışıyken panel davranışı | UNKNOWN | UNKNOWN |
| Otomatik VS Code pencere eşleşmesi ve odaklama | UNKNOWN · Ayrı entegrasyon gerekir | UNKNOWN · Ayrı entegrasyon gerekir |

`Stop` sağlayıcının yanıt turu sınırını bildirir. `PermissionRequest` için belgelenen izin akışları ve Claude'un `AskUserQuestion` ya da MCP `Elicitation` sinyalleri panelde fiilen bekleyen kullanıcı girdisi için canlı kanıt sağlamaz. Otomatik ayrıştırma testleri bu olayların gerçek panelde teslim edildiğini doğrulamaz. [Claude hook referansı](https://code.claude.com/docs/en/hooks) · [Codex hook referansı](https://learn.chatgpt.com/docs/hooks)

**Canlı CLI sonucu UNKNOWN.** PATH üzerindeki Codex CLI sürümü **0.173.0-alpha.4.1** olarak ölçüldü. Claude uzantısından gelen CLI için sürüm ve yardım komutları ile sentetik `Stop` kontrolü başarılıydı. İlk Claude CLI denemesinde mesaj panele gönderildi. İkinci denemede CLI çıkış kodu 1 ile kapandı ve canlı kayıt oluşmadı. İlk denemede varsayılan Claude ayar dosyasının metaverisinde kaynağı belirlenemeyen bir değişiklik gözlendi.

**Son Rust kontrolleri.** `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` (24/24) ve `cargo build --release` başarıyla tamamlandı.

## Onaydan sonra çalıştırılacak plan

1. Sahibi onayladıktan sonra ayrı, geçici bir workspace ve VS Code kullanıcı veri dizini aç. Önce etkili `CLAUDE_CONFIG_DIR` veya `CODEX_HOME` yolunu kontrol et. Geçici yapılandırmayı kullanarak giriş gerekiyorsa kullanıcı normal giriş akışını tamamlar. [VS Code örnek izolasyonu](https://code.visualstudio.com/docs/configure/command-line#_isolating-vs-code-instances) · [Codex ortam değişkenleri](https://learn.chatgpt.com/docs/config-file/environment-variables#core-locations)
2. [README'deki Windows kurulumunu](README.md#kl-002--olay-yakalama) kullanarak tek `Stop` hook'unu geçici Claude `.claude/settings.local.json` veya Codex `.codex/hooks.json` dosyasına yerleştir. Claude için **Customize → Hooks**, Codex için **Codex Settings → Hooks** ekranında komutu incele. Codex proje güvenini ve hook onayını ayrı ayrı doğrula.
3. Kullanıcı yeni panel sohbetine kısa bir test mesajı gönderir. Yakalayıcıdan olay türünü, kayıt sayısını, oturum takma kimliğini ve çalışma dizini eşleşmesini kontrol et. Çoklu oturum denemesinde başta sırayla, sonrasında aynı sohbetlerden birbirine yakın zamanda birer mesaj gönder.
4. İzin, kullanıcı girdisi ve kapanış gibi açık konuları ayrı izinli testlerde ölç. İzin yanıtını kullanıcı verir. Limit sinyalini yalnızca doğal olarak gözlenirse kaydet. CLI denemelerini panelden bağımsız olarak kaydet.
5. Yalnızca test pencerelerini kapat. Geçici yapılandırma, olay kayıtları ve anahtarı kaldır. Korumalı ve kilitli dosyaları yerinde bırak.

## Mimari notlar ve KL-003 planı

| Kavram | Sorumluluk |
|---|---|
| **Session ID** | Sağlayıcının sohbet kimliği. Registry anahtarı `(provider, session_id)` olur. Kimliği eksik olay ilişkilendirilmemiş kalır. |
| **Configuration ID** | Sağlayıcı, çözümlenen yapılandırma dizini ve varsa açıkça belirtilen profil üzerinden tanımlanan kaynak metaverisi. Bir yapılandırma birden çok oturuma ait olabilir. |
| **Workspace ID** | Klauvie'nin çalışma alanını temsil etmesi için tasarlanacak kimlik. Spike bildirilen `cwd` ve onun deneme başına takma kimliğini karşılaştırır. Kalıcı workspace kimliği için yol normalizasyonu ve eşleşme kuralları gerekir. |

1. Saf Rust **Session Registry** içinde oturumları `(provider, session_id)` ile ayır. Configuration ve workspace metaverisini, son görülme zamanını ve asgari olay geçmişini tut.
2. Oturum durum makinesini doğrulanmış sinyallerle başlat. `Stop` yanıtı incelemeye hazır durumunu üretir. İzin ve kullanıcı girdisi bekleme geçişleri gerçek panel kanıtına bağlıdır. Kanıt eksikse durum `unknown` kalır.
3. Güvenilir olay kimliği varsa tekrarları ayıkla. Sağlayıcı sırası varsa onu kullan. Diğer durumda yerel gözlem sırasını sakla ve geç gelen olayların yeni durumu yanlışlıkla geriye almasını önle. Aynı türdeki farklı turları tek kayda indirgeme.
4. Ortak workspace ve yapılandırmadaki farklı oturumları, eksik kimliği, tekrarları ve sıra dışı teslimi otomatik testlerle kapsa. Geçmişte yalnızca metaveri tut ve 7/30 günlük saklamayı ayrı katmanda uygula.
5. **VS Code Window Mapping** için isteğe bağlı bir entegrasyon tasarla. Oturum ile pencereyi bağlayan bağımsız ve doğrulanabilir bir sinyal gerekir.

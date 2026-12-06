# KL-007 · Masaüstü uygulama katmanı

> **Durum:** Onaylı mimari, 2026-12-06. Uygulama KL-007 task'larında yapılıyor. Bu belgedeki yapılar henüz kodda yoksa **planlı** sayılır. Uygulanan her parça kendi testleriyle doğrulanınca bu belge güncellenir.

Bu belge Tauri 2 masaüstü kabuğunu ve Tauri'den bağımsız uygulama katmanını tanımlar. Hook IPC'si [IPC.md](IPC.md), kalıcılık ve runtime [STORAGE.md](STORAGE.md), sağlayıcı kanıtı [PROVIDER_COMPATIBILITY.md](PROVIDER_COMPATIBILITY.md) belgesindedir. Görsel tasarım yerel `design/` belgelerindedir ve depoya girmez. Bu belgedeki ilk ekran tasarımı Dashboard v0.2.1'dir.

## Katmanlar

```text
apps/desktop/src          React 19 + TypeScript (Vite), WebView2
      │ invoke / listen("dashboard://changed")
apps/desktop/src-tauri    klauvie-desktop: pencere, tray, komut kaydı, capability
      │
crates/klauvie-app        Tauri'siz: DTO, RuntimeService aktörü, doğrulama, PanelTrust kalıcılığı
      │
klauvie-integrations::RuntimeHost → core, domain, storage
```

- `klauvie-app` Tauri'ye bağımlı değildir. Windows ve Ubuntu CI'da derlenir ve test edilir. Komut mantığı buradadır. Tauri komutları ince sarmalayıcıdır.
- `klauvie-desktop` workspace üyesidir ama kök `default-members` listesinde yer almaz. Yalnızca Windows `desktop` CI işinde `-p klauvie-desktop` ile derlenir. Ubuntu işi webkit2gtk gerektirmez.
- UI SQLite'a, hook dosyalarına veya dosya sistemine doğrudan erişmez.
- Frontend: Vite, Tailwind v4, `lucide-react`, yerel paketlenmiş DM Sans ve JetBrains Mono. Paket yöneticisi npm, kurulum `npm ci`. State kütüphanesi, router ve headless UI kütüphanesi yoktur. DTO tipleri elle yazılır, bir contract JSON testi Rust ile uyumu korur.

## RuntimeService sözleşmesi

`RuntimeHost` tek bakım slotuna sahiptir. Eşzamanlı `snapshot` çağrısı `Capacity` döndürebilir. Bu yüzden host'a tek bir aktör iş parçacığı sahip olur.

| Konu | Kural |
| --- | --- |
| Kuyruk | Sınırlı `mpsc`, kapasite 32. Doluysa `AppError::Busy` döner. Sınırsız bekleme yoktur. |
| Okuma birleştirme | Bekleyen bir `get_dashboard` varken gelen yeni istek aynı sonucu bekler (single-flight). |
| Zaman aşımı | Okuma 5 sn, bakım 10 sn. Aşılırsa `AppError::Timeout` döner. Başlamış işlem kesilmez, sonucu atılır. Okundu ve Kapat idempotenttir. |
| Eski yanıt | Frontend istek kimliği ve revision ile eski yanıtı atar. |
| Kapanış | Yeni istekler `ShuttingDown` alır. Kuyruktakiler aynı hatayla yanıtlanır. `shutdown()` aktör iş parçacığında çalışır (≤ 2 sn). Tauri `ExitRequested` en çok 3 sn bekletilir. |
| Revision olayı | Revision değişimleri 16 ms içinde birleştirilir ve `dashboard://changed` olarak yayılır. Frontend önce dinler, sonra ilk görünümü alır ([STORAGE.md](STORAGE.md) sırası). |
| Bekleyen özet | Aktör tek seferlik `take_silent_pending_summary()` sonucunu saklar. Frontend `acknowledge_pending_summary()` çağırana kadar her görünümde döner. Yeni süreçte yeniden hesaplanır. |
| Zaman damgası | Okundu ve Kapat zamanı backend'de alınır. İstemciden zaman kabul edilmez. |

**64 bit değerler.** `revision` (u64) ve `receipt` (i64) JSON'da ondalık string olarak taşınır. Frontend bunları opak kimlik olarak kullanır ve yalnızca `BigInt` ile karşılaştırır. Milisaniye zaman damgaları `Number.MAX_SAFE_INTEGER` altında kalır ve sayı olarak taşınır. Rust tarafı bu sınırı denetler. Sınır değerleri tur testiyle korunur.

**Oturum ve bildirim eşlemesi.** `NotificationSummary.session` alanı oturum anahtarını taşır. Eşleme bu alanla yapılır ve gerçek `launch_portable` host'uyla test edilir.

## Dashboard görünümü ve sayfalama

Oturum sayfası `last_seen_utc DESC` sırasıyla 50 kayıt döndürür. Uzun süredir yanıt bekleyen bir oturum bu sayfanın dışına düşebilir. Bu yüzden storage'a tek bir okuma eklenir: `dashboard_overview()`. Runtime bunu mevcut bakım slotunda çalıştırır.

- Bitmemiş ve `NeedsAttention` ya da `ReadyToReview` durumundaki bütün oturumlar ayrı sorguyla gelir. Üst sınır 200'dür. Aşılırsa `overflow` ve gerçek toplam döner.
- Segment ve bildirim sayaçları `GROUP BY` sayımlarından gelir. Sayfadaki öğe sayısı sayaç olarak kullanılmaz. "Son bilinen" ayrımı runtime'daki canlı oturum setinden hesaplanır.
- Diğer oturumlar 50'şer yüklenir, en çok 200'e kadar. Revision değişince cursor saklanmaz. Aktör yüklenen pencere boyutunu hatırlar ve ilk sayfayı `limit = N` ile yeniden çeker. Fazlası "Daha eski N oturum gösterilmiyor" satırıyla bildirilir.
- `snapshot` isteğe bağlı `limit` alır. Varsayılan 50 kalır.

## PanelTrust: üç bağımsız kavram

| Kavram | Kaynak | Anlamı | Anlamı değil |
| --- | --- | --- | --- |
| Bağlantı sağlığı (`HealthCheck`) | Klauvie'nin canlı yerel kontrolü | Hook bu yapılandırmada Klauvie'ye ulaşıyor. | Yetenek doğrulaması veya kullanıcı güveni |
| Yetenek sözleşmesi | [PROVIDER_COMPATIBILITY.md](PROVIDER_COMPATIBILITY.md) ve koddaki sabit tablo | Sağlayıcı ve yüzey için kanıtlanmış davranış | Kullanıcı onayıyla değişmez. |
| Kullanıcı güveni (`PanelTrust` kaydı) | Kullanıcının açık eylemi | Sözleşmenin izin verdiği yeteneklerin durum ve bildirim üretmesine izin | Bir yeteneği VERIFIED yapmaz. Olayın panelden geldiğini kanıtlamaz. |

Bir olay ancak üç koşul birlikteyse durum veya bildirim üretir: güven kaydı vardır, yetenek sözleşmede production için izinlidir ve kayıtta seçilidir. Diğer olaylar `ObservedOnly` kalır.

**Production için izinli yetenekler (sözleşme sürümü 1):**

| Yetenek | Claude CLI | Claude VS Code | Codex CLI | Codex VS Code |
| --- | --- | --- | --- | --- |
| `Stop` | Hayır | **Evet** | Hayır | **Evet** |
| `Write`, `PermissionRequest`, `AskUserQuestion` | Hayır | **T2b.1 canlı doğrulamasına bağlı** | Hayır | Hayır |

Claude VS Code `Write`, izin ve soru gözlemlerinin teslimi KL-004'te doğrulandı. Bu gözlemlerin durum ve bildirime dönüşmesi ise PROVIDER_COMPATIBILITY'de hâlâ PENDING. Sahip kararı (2026-12-06): Bu üç yetenek T2b.1'de gerçek VS Code panelinden gelen olaylarla canlı doğrulanır. Doğrulanan yetenek sözleşmeye eklenir, doğrulanamayan `ObservedOnly` kalır.

**T2b.1 · Sağlayıcı yeteneklerinin canlı doğrulaması.** Her yetenek için teslim, normalizasyon, domain durum geçişi ve bildirim üretimi ayrı ayrı kaydedilir. Beklenen sonuçlar:

| Olay | Beklenen durum | Beklenen bildirim |
| --- | --- | --- |
| `Write` | Yalnızca etkinlik gözlemi (`ActivityObserved`) | Yok |
| `PermissionRequest` | `NeedsAttention(Permission)` | P1 |
| `AskUserQuestion` | `NeedsAttention(Question)` | P1 |
| `Stop` | `ReadyToReview`; başarı anlamına gelmez | Mevcut sözleşmeye göre |

- Kanıt yalnızca gerçek VS Code panelinden gelen olaylardır. Terminal (CLI) olayları panel doğrulaması sayılmaz.
- Canlı doğrulama, birim ve entegrasyon testlerinden ayrı raporlanır. Otomatik testler canlı kanıtın yerine geçmez.
- Codex'in desteklediği diğer sinyallerin doğrulama seviyeleri de kontrol edilir ve PROVIDER_COMPATIBILITY'ye işlenir.
- Hook yapılandırması kullanıcı onayı olmadan değiştirilmez.
- Başarılı doğrulamalardan sonra PROVIDER_COMPATIBILITY.md ve bu sözleşme tablosu güncellenir.

**Kurallar:**

- Onay ekranı izinli olmayan yetenekleri seçilebilir göstermez. Bunlar "henüz doğrulanmadı" bilgisiyle listelenir.
- `HealthCheck=Verified` onay için ön koşuldur, tek başına güven vermez.
- Yüzey (VS Code paneli / CLI) kullanıcının beyanıdır. Sözleşme satırı bu beyana göre seçilir. UI bunu yalnızca teknik ayrıntılarda "(beyan)" etiketiyle gösterir.
- Güven akışı hook kurmaz, onarmaz ve hook dosyası değiştirmez. Hook değişikliği [HOOK_MANAGEMENT.md](HOOK_MANAGEMENT.md) kurallarıyla ve ayrı onayla yapılır.

**Yaşam döngüsü:**

- Kayıt anahtarı `(provider, configuration_id)`. `configuration_id`, `Configuration::wire_id()` değeridir. Kayıtta seçilen yetenekler, beyan edilen yüzey, sözleşme sürümü, onay zamanı ve dizin tutulur. İçerik tutulmaz.
- Dizin taşınır veya silinirse kimlik değişir. Eski kayıt hiçbir olayla eşleşmez ve "geçersiz, yeniden onay gerekir" olarak gösterilir. Kaydı yalnızca kullanıcı kaldırır.
- Hook değişip sağlık `Verified` olmaktan çıkarsa kayıt korunur, sağlık "onarım gerekir" gösterir.
- Sözleşmede izni kalkan yetenek kendiliğinden etkisiz olur. Yeni izin verilen yetenek otomatik seçilmez.
- Başlangıçta kayıtlar `launch_default` öncesi okunur ve sözleşmeyle kesiştirilir. Okuma hatasında güven listesi boş başlar ve hata sağlık şeridinde görünür.
- Kalıcılık SQLite migration 004 `panel_trust` tablosundadır. İleri migration ve v3 yedeğinden dönüş test edilir.
- Geri almada yeni olaylar hemen `ObservedOnly` olur. O yapılandırmanın oturumları silinmez, `LastKnown` olur ve "Bağlantıya güven geri alındı · son bilinen durum, artık güncellenmiyor" metni gösterilir. Açık bildirimler kalır ve kullanıcı tarafından yönetilir.
- Runtime güven listesini yeniden başlatmadan değiştirebilir (`replace_panel_trust`). Bu değişiklik ayrı review alır. `unsafe` kullanılmaz.

## Güvenlik

**CSP (production):**

```text
default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self';
connect-src ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'
```

- Uzak URL ve CDN yoktur. Vite HMR gevşekliği yalnızca `devCsp` içindedir. Production CSP'de `localhost`, `unsafe-eval` ve script için `unsafe-inline` bulunmadığı test edilir. CSP, `tauri build` ile üretilen WebView2 derlemesinde ayrıca doğrulanır.
- `withGlobalTauri: false`, `freezePrototype: true`.

**Capability.** Yalnızca `main` penceresi. `core:default` verilmez. Gereken olay izinleri ve uygulama komutları tek tek açılır. Opener, shell, fs, http ve dialog izni yoktur. Capability dosyası snapshot testiyle korunur.

**Komut girdileri.** Her girdi Rust'ta domain kurucularıyla doğrulanır. Hatalar tipli DTO'dur ve yol veya sır içermez.

**Klasör açma (`open_workspace_folder`).** Frontend yalnızca `{provider, sessionId}` gönderir. Yol hook'tan gelmiş olduğu için güvenilmez kabul edilir. Komut yalnızca kullanıcı tıklaması veya Enter ile çağrılır. Aynı oturum için saniyede bir çağrı kabul edilir.

| Yol | Sonuç |
| --- | --- |
| Boş, göreli, aygıt yolu (`\\.\`, `CON`, `NUL` …) | Reddedilir. |
| UNC veya ağ sürücüsü | Reddedilir: "Ağ konumları güvenlik nedeniyle açılmıyor". |
| Symlink veya junction | Kanonik hedef aynı kurallardan geçerse ve dizinse açılır. Kanonik yol gösterilmez ve loglanmaz. |
| Var olmayan yol veya dosya | Reddedilir: "Klasör bulunamadı". |
| Yerel dizin | `explorer.exe`, kanonik yol tek argüman olarak verilerek `Command::new` ile başlatılır. Shell ve `cmd /c` kullanılmaz. |

Bu davranış `FolderOpener` platform trait'inin Windows uygulamasıdır. `tauri-plugin-opener` kullanılmaz. Klasör açma dışında süreç başlatılmaz.

**Tek örnek.** `tauri-plugin-single-instance` ikinci GUI kopyasını yakalayıp ilk pencereyi öne getirir. Runtime örnek kilidi veri dizinini korur. Sıra: plugin, pencere, `launch_default`. Kilit yine de `FocusExistingInstance` döndürürse uygulama "Klauvie zaten çalışıyor" hatasını gösterir ve yeniden denemeye izin verir.

## Pencere ve tray

En küçük boyut 800×600, açılış 1280×800. Kapatma pencereyi tray'e gizler. Tray menüsü: Klauvie'yi aç ve Çıkış. Sol tık pencereyi açar. UI yalnızca Warm Dark temasını kullanır.

## Varlıklar

- Uygulama ikonu onaylı `icon.png` dosyasından `tauri icon` ile üretilir. Geometri ve renk değişmez.
- Vie kırpmaları, yonca SVG'si ve CC/Cx harf rozetleri geçicidir. Hepsi `apps/desktop/src/assets/provisional/` modülünde durur ve release varlığı sayılmaz. Bu varlıklarla yapılan bir release, notlarında bunu belirtir. CC/Cx sağlayıcı logosu değildir.
- Production derlemesinde sahte oturum, fixture veya demo paneli yoktur. `dist` taraması bunu denetler.

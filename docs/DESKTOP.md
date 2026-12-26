# KL-007 · Masaüstü uygulama katmanı

> **Durum:** Onaylı mimari, 2026-12-06. Uygulama KL-007 task'larında yapılıyor. Bu belgedeki yapılar henüz kodda yoksa **planlı** sayılır. Uygulanan her parça kendi testleriyle doğrulanınca bu belge güncellenir.

Bu belge Tauri 2 masaüstü kabuğunu ve Tauri'den bağımsız uygulama katmanını tanımlar. Hook IPC'si [IPC.md](IPC.md), kalıcılık ve runtime [STORAGE.md](STORAGE.md), sağlayıcı kanıtı [PROVIDER_COMPATIBILITY.md](PROVIDER_COMPATIBILITY.md) belgesindedir. Görsel tasarım yerel `design/` belgelerindedir ve depoya girmez. Bu belgedeki ilk ekran tasarımı Dashboard v0.3'tür: v0.2.1 davranışı ve D.4 görsel yönü (2026-12-10).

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

Oturum sayfası `last_seen_utc DESC` sırasıyla 50 kayıt döndürür. Uzun süredir yanıt bekleyen bir oturum bu sayfanın dışına düşebilir. Bu yüzden storage'a iki okuma eklendi (T2b):

- `Storage::dashboard_overview()`: Dashboard'un bölümleri, sayaçları ve masanın not adayları.
- `Storage::session_notifications()`: tek oturumun çekmece bildirimleri.

Runtime ikisini de mevcut tek bakım slotunda çalıştırır: `RuntimeHost::dashboard_overview(provider, windows)` ve `RuntimeHost::session_notifications(session, active, dismissed)`. Mevcut `snapshot()` değişmedi; varsayılan 50 kalır.

**Tek tutarlı okuma.** Bölümler, sayaçlar ve bildirim listesi tek bir SQLite okuma işleminde okunur. Okumalar yazmayla aynı tek writer iş parçacığında, tek bakım slotunda sırayla çalışır. Bu yüzden bir okuma, yarım kalmış bir yazmayı göremez ve bir revision'ın verisi başka bir revision'ınkiyle karışmaz. Eşzamanlı bir yazarla "okuma sırasında yazma" testi deterministik kurulamaz: iki işlem aynı anda çalışamadığı için böyle bir ara durum oluşmaz. Tutarlılık yapı gereği sağlanır, zamanlamaya bağlı bir testle değil.

**Masanın not adayları.** Overview'daki bildirimler geçmişin bir sayfası değil, Vie'nin masasında not olabilecek bildirimlerdir (`DeskNotifications`):

- Kapatılmamış ve okunmamış bildirimler. Oturumu artık beklemeyen bir soru veya izin bunun dışındadır.
- Okunmuş ama canlı oturumu hâlâ bekleyen soru ve izinler.
- Oturum, öncelik ve okunma durumu başına yalnızca en yenisi. Önce soru ve izinler, sonra incelemeler, en son "son bilinen" oturumlar gelir; her grupta en yeni önce.

24 Aralık 2026'ya kadar burada kapatılmamış bildirimlerin ilk 50'si okunuyordu. Okunmuş soru ve izinler de sayıldığı ve öne sıralandığı için, 50'yi geçtiklerinde yeni "incelemeye hazır" bildirimleri ekrana hiç ulaşmıyordu. Masa boş kalıyor, Vie tepki vermiyordu; bildirim merkezi ise doğruydu. Hangi notların görüneceğine yine arayüz karar verir (`lib/sessions.ts::deskNotes`), kurallar değişmedi.

**Bölümler.** Her oturum Rust'ta tek bir bölüme atanır (`DashboardSection::of`). Kurallar sırayla uygulanır:

| Kural | Bölüm | Sıra |
| --- | --- | --- |
| Bitmiş ya da durumu bilinmiyor | Diğer (`other`) | `last_seen` DESC, id DESC |
| Bu süreçte doğrulanmamış | Son bilinen (`lastKnown`) | Önce `NeedsAttention`, sonra `last_seen` DESC, id DESC |
| Canlı `NeedsAttention` | Bekleyen (`waiting`) | En eski bekleyen önce: `coalesce(state_changed, last_seen)` ASC, id ASC |
| Canlı `ReadyToReview` | İncelemeye hazır (`review`) | Aynı anahtar DESC, id DESC |
| Canlı `ActivityObserved` | Etkinlik (`activity`) | `last_seen` DESC, id DESC |

"Canlı", bu süreçte doğrulanmış oturum setidir. Eşit zaman damgalarında satır kimliği sırayı belirler.

**Pencereler: değiştir, birleştirme.**

- Her bölümün kendi penceresi vardır. Pencere, bölümün başından kaç oturum okunacağını belirler. Her yanıt, bir öncekinin **yerine geçer**; istemci listeleri birleştirmez.
- Cursor ve `restarted` bayrağı yoktur. "Daha fazla göster" pencereyi büyütür ve görünümü baştan yeniden okur. Bu yüzden arada bir değişiklik olsa bile kayan sayfalama çift kayıt ya da atlama üretmez ve ilerleme hiçbir zaman engellenmez.
- Aktör pencereleri saklar. Revision değişiminde ve yenilemede korunurlar. Host yeniden başlatılınca korunur, sağlayıcı filtresi değişince başlangıç değerine döner. Aynı sağlayıcıyı yeniden seçmek pencereleri değiştirmez.

| Liste | Başlangıç | Artış | En çok |
| --- | --- | --- | --- |
| Bekleyen, İncelemeye hazır, Son bilinen | 200 | 200 | 1.000 |
| Etkinlik, Diğer | 50 | 50 | 200 |
| Çekmece: açık ve kapatılmış bildirimler (ayrı ayrı) | 50 | 50 | 1.000 |

- Her bölüm gerçek toplamı (`total`) ve `more` bayrağını taşır. `more`, pencere en çok değerin altındaysa ve yüklenen sayı toplamdan azsa doğrudur.
- En çok değerin ötesi listelenmez, yalnızca sayılır. UI bunu "Daha eski N oturum gösterilmiyor" satırıyla söyler.
- **Bilinen sınır:** Tek bir bölümde 1.000'den fazla oturum olursa fazlası yalnızca toplamda görünür. 200'den fazla öncelikli oturumun hepsi 1.000'e kadar erişilebilir; bu, servis testiyle 452 oturumla doğrulanır.

**Sağlayıcı filtresi.**

- `select_provider(all | claude | codex)` bölümleri ve bildirim listesini filtreler. Toplamlar seçilen sağlayıcıya göre hesaplanır. Bu yüzden "Tümü" görünümünün ilk penceresinde hiç Codex oturumu olmasa bile Codex seçilince Codex'in kendi toplamı ve listesi gelir; boş bir Claude sayfası gösterilmez.
- `session_counts` ve `notification_counts` her filtrede bütün sağlayıcıları kapsar. Her satır kendi sağlayıcısını taşır, böylece rozetler ek okuma gerektirmez.

**Oturum çekmecesi.**

- Dashboard bildirim listesi yalnızca masanın not adaylarını, en çok 50 öğe olarak taşır. Bu yüzden bir oturumun bildirimleri o listede olmayabilir.
- Çekmece kendi okumasını yapar: o oturumun açık ve kapatılmış bildirimleri, gerçek toplamları ve okunmamış sayısı. Sorgular `notifications_by_session` indeksini kullanır; satır başına ayrı sorgu yoktur.
- Başka bir oturum açılınca çekmece pencereleri 50'ye döner.
- **Receipt doğrulaması:** Okundu ve Kapat, yalnızca son Dashboard görünümündeki ya da son çekmece görünümündeki receipt'leri kabul eder. Arayüz çekmecede yalnızca Kapat'ı sunar; okundu, çekmece açılınca `change_notifications` ile yazılır. Diğer receipt'ler `NotFound` döner.
- Oturum girdisi (`{provider, sessionId}`) domain kurucusundan geçer. Geçersizse `InvalidInput { field: session }` döner.

**Neden 256 ve 4.096.**

- `RegistryLimits.sessions` = 256, çekirdekteki durum önbelleğinin sınırıdır (oturum başına durum makinesi ve olay geçmişi). Bu önbellekten çıkarılan bir oturum, eskiden canlı setten de düşüyor ve doğrulanmış olduğu halde `LastKnown` görünüyordu. Bu bulgu T2b review'unda düzeltildi.
- Doğrulanmış oturumlar artık ayrı bir sette tutulur: `RegistryLimits.verified_sessions` = 4.096 (anahtar başına birkaç yüz bayt, toplam 2 MiB'ın altında). Set dolarsa en uzun süre önce doğrulanan anahtar unutulur; o oturum yeni bir uygun olay gönderene kadar `LastKnown` görünür.
- Storage aynı sınırı `MAX_LIVE_SESSIONS` = 4.096 ile denetler. Limit doğrulaması `verified_sessions` değerinin bu sınırı aşmasına izin vermez.
- Bu davranış 300 canlı oturumla runtime testinde korunur.

**Sayaçlar.**

- `session_counts`: sağlayıcı × ajan durumu × yaşam döngüsü × freshness kırılımında `GROUP BY` sayımları. Freshness canlı setten hesaplanır.
- `notification_counts`: saklanan bütün bildirimler için sağlayıcı × tür × öncelik × okundu × kapatıldı kırılımı. Okunmamış ve aktif sayılar bu kırılımdan türetilir.
- Sayfadaki öğe sayısı hiçbir zaman sayaç olarak kullanılmaz.
- Her oturum kartı kendi okunmamış ve aktif bildirim sayısını taşır. Eşleme oturum anahtarıyla yapılır.

**Sorgular ve indeksler.**

- Yeni indeks ya da migration eklenmedi; migration 004 T2c'ye ayrılmıştır.
- Her bölüm iki sorguyla okunur: biri penceredeki satırları, diğeri bölümün toplamını getirir. Satır başına ayrı sorgu yoktur. Kartların bildirim sayıları satır sorgusunun içinde, yalnızca penceredeki satırlar için hesaplanır.
- Canlı anahtarlar önce benzersiz `(provider, provider_session_id)` indeksiyle satır kimliğine çevrilir (önbelleğe alınmış ifadeyle nokta sorguları). Ardından tek bir JSON parametresiyle (`json_each`) verilir; böylece SQL metni canlı setten bağımsız kalır.
- `EXPLAIN QUERY PLAN` bir testle korunur:
  - Her bölümün ve çekmecenin bildirim sayıları `notifications_by_session` indeksini kullanır.
  - Sağlayıcı filtresiz Son bilinen bölümü (`NOT IN`) ve `GROUP BY` sayımları `sessions` tablosunu tarar, çünkü `state` için indeks yoktur. Ölçümler bu taramanın 10.000 oturumda bile kabul edilebilir kaldığını gösterdiği için yeni indeks eklenmedi.

**Ölçüm** (release, 20 koşu medyanı; tek geliştirici makinesi, `overview_timing`):

| Oturum | Pencereler | Canlı anahtar yok | 256 canlı anahtar | Sınırda canlı anahtar |
| --- | --- | --- | --- | --- |
| 100 | Varsayılan | 0,60 ms | 0,72 ms (100) | — |
| 1.000 | Varsayılan | 1,73 ms | 2,39 ms | 3,14 ms (1.000) |
| 1.000 | En büyük | 2,89 ms | 3,24 ms | 3,26 ms (1.000) |
| 10.000 | Varsayılan | 8,93 ms | 12,84 ms | 29,16 ms (4.096) |
| 10.000 | En büyük | 14,68 ms | 25,22 ms | 39,68 ms (4.096) |

- Çekmece okuması her boyutta 0,1 ms'nin altında kalır.
- Önceki ölçüm (tek öncelik listesi ve 50 diğer oturum, 10.000 oturum, 256 canlı anahtar): 8,38 ms. Artış, varsayılan görünümün artık 250 yerine en çok 700 satır okumasından gelir; satır başı maliyet değişmedi.
- 4.096 canlı anahtar ve en büyük pencereler, pratikte beklenmeyen bir üst sınırdır.

## Bildirim içeriği (KL-010)

`NotificationItem.content` boş olabilir. Doluysa `kind: 'questions'` (sorular, seçenekler, çoklu seçim bilgisi) ya da `kind: 'permission'` (araç, işlem türü, program, dosya adı, açıklama) taşır. Arayüz D.4 düzenini korur:

- **Vie'nin masası.** Not, Vie'nin genel cümlesi yerine ilk sorunun metnini ya da `araç · program` özetini gösterir. En çok 3 satır görünür, fazlası kesilir. Birden çok soruda "+N soru daha" eklenir. Kısa ve dar pencerede önizleme, Vie'nin cümlesi gibi gizlenir.
- **Çekmece.** Tam sorular, seçenekler ve açıklamalar ya da izin özeti tanım listesi olarak gösterilir. Seçenekler salt okunurdur, düğme veya onay kutusu yoktur. Kısaltılmış içerikte bunu söyleyen bir not görünür.
- **Zaman dili.** Başlık yalnızca bekleme doğrulanmışsa "yanıtını bekleyen" der. Ajan devam ettiyse veya not kapatıldıysa geçmiş zaman kullanılır. `lastKnown` oturumlarda başlık ve masa notu "yeniden başlatmadan önce" der ve bekleme cümlesi gösterilmez.
- İçerik yoksa notlar önceki genel metinle gösterilir. Sağlayıcı metni çevrilmez; arayüz metinleri `content.*` anahtarlarıyla TR/EN'dir.

## PanelTrust: üç bağımsız kavram

| Kavram | Kaynak | Anlamı | Anlamı değil |
| --- | --- | --- | --- |
| Bağlantı sağlığı (`HealthCheck`) | Klauvie'nin canlı yerel kontrolü | Hook bu yapılandırmada Klauvie'ye ulaşıyor. | Yetenek doğrulaması veya kullanıcı güveni |
| Yetenek sözleşmesi | [PROVIDER_COMPATIBILITY.md](PROVIDER_COMPATIBILITY.md) ve koddaki sabit tablo | Sağlayıcı ve yüzey için kanıtlanmış davranış | Kullanıcı onayıyla değişmez. |
| Kullanıcı güveni (`PanelTrust` kaydı) | Kullanıcının açık eylemi | Sözleşmenin izin verdiği yeteneklerin durum ve bildirim üretmesine izin | Bir yeteneği VERIFIED yapmaz. Olayın panelden geldiğini kanıtlamaz. |

Bir olay ancak üç koşul birlikteyse durum veya bildirim üretir: güven kaydı vardır, yetenek sözleşmede production için izinlidir ve kayıtta seçilidir. Diğer olaylar `ObservedOnly` kalır.

**Production için izinli yetenekler (sözleşme sürümü 5):**

| Yetenek | Claude CLI | Claude VS Code | Codex CLI | Codex VS Code |
| --- | --- | --- | --- | --- |
| `Stop` | Hayır | **Evet** | Hayır | **Evet** |
| `Write`, `PermissionRequest`, `AskUserQuestion` | Hayır | **Evet** (v2, 10 Aralık 2026 canlı doğrulaması) | Hayır | Hayır. Codex `PermissionRequest` doğrulanmadı; Codex soru (`CodexRequestUserInput`) VS Code panelinde açık |
| `Subagents` (`SubagentStart`/`SubagentStop`) | Hayır | **Evet** (v3, 17 Aralık 2026 canlı doğrulaması) | Hayır | **Evet** (v4, 23 Aralık 2026 canlı olayları) |
| `Interrupt` | Hayır | **Evet** (v5, canlı olay) | Hayır | **Evet** (v5, canlı olay) |

Claude VS Code `Write`, izin ve soru gözlemlerinin teslimi KL-004'te doğrulandı. Bu gözlemlerin durum ve bildirime dönüşmesi ise PROVIDER_COMPATIBILITY'de hâlâ PENDING. Sahip kararı (2026-12-06): Bu üç yetenek T2b.1'de gerçek VS Code panelinden gelen olaylarla canlı doğrulanır. Doğrulanan yetenek sözleşmeye eklenir, doğrulanamayan `ObservedOnly` kalır.

**T2b.1 · Sağlayıcı yeteneklerinin canlı doğrulaması.** Her yetenek için teslim, normalizasyon, domain durum geçişi ve bildirim üretimi ayrı ayrı kaydedilir. Beklenen sonuçlar:

| Olay | Beklenen durum | Beklenen bildirim |
| --- | --- | --- |
| `Write` | Yalnızca etkinlik gözlemi (`ActivityObserved`) | Yok |
| `PermissionRequest` | `NeedsAttention(Permission)` | P1 |
| `AskUserQuestion` | `NeedsAttention(Question)` | P1 |
| `PostToolUse(AskUserQuestion)`, ana tur | Kendi turunun tek açık sorusunu kapatır: `ActivityObserved` | Yok |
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
- Güven akışı hook kurmaz, onarmaz ve hook dosyası değiştirmez. Hook değişikliği ayrı bir eylemdir: `plan_provider_setup` değişikliği gösterir, `apply_provider_setup` kullanıcı onayından sonra uygular ([HOOK_MANAGEMENT.md](HOOK_MANAGEMENT.md)). Tek birleşik eylem bağlantıyı kaldırmaktır (`removeHooks`): Klauvie'nin hook'ları dosyadan çıkarılır, ancak bu başarılı olursa izleme onayı da silinir. İki komut da yalnızca ana pencereye açıktır.

**Kullanıcıya gösterilen durum (KL-015A):** üç kavramdan tek bir bağlantı durumunu Rust üretir (`klauvie-app::connection`). Entegrasyonlar ekranı bu değeri yalnızca çevirir, kendi kuralı yoktur. Tablo [ONBOARDING.md](ONBOARDING.md) belgesindedir.

**Entegrasyonlar (KL-015D):** Ayarlar'ın bir bölümüdür ve dört kartı vardır: Claude Code, Codex, VS Code eki (Klauvie Bridge) ve ilk kurulumu yeniden başlatma. Sağlayıcı kartı sırayla şunları yanıtlar: bağlı mı, araç kurulu mu, hangi izinler verildi, eksik olan adım ne. Onarma, izinleri değiştirme ve bağlantıyı kaldırma aynı kartın düğmeleridir; değişiklik yapan her düğme önce kendi penceresinde sorar. Ayar dosyası, kimlik, sözleşme ve teslim bilgileri kapalı gelen "Gelişmiş ayrıntılar" bölümündedir. Onay penceresi ve eklenti kurulumu ilk kurulum ekranlarıyla aynı bileşenlerdir (`components/integrations`).

**Yaşam döngüsü:**

- Kayıt anahtarı `(provider, configuration_id)`. `configuration_id`, `Configuration::wire_id()` değeridir. Kayıtta seçilen yetenekler, beyan edilen yüzey, sözleşme sürümü, onay zamanı ve dizin tutulur. İçerik tutulmaz.
- Dizin taşınır veya silinirse kimlik değişir. Eski kayıt hiçbir olayla eşleşmez ve "geçersiz, yeniden onay gerekir" olarak gösterilir. Kaydı yalnızca kullanıcı kaldırır.
- Hook değişip sağlık `Verified` olmaktan çıkarsa kayıt korunur, sağlık "onarım gerekir" gösterir.
- Sözleşmede izni kalkan yetenek kendiliğinden etkisiz olur. Yeni izin verilen yetenek otomatik seçilmez.
- Başlangıçta kayıtlar `RuntimeHost::start()` içinde, örnek kilidi alınıp SQLite açıldıktan sonra ve alıcı başlamadan önce okunur, sözleşmeyle kesiştirilir. `launch_default` öncesi okuma, kilitsiz ikinci bir DB açılışı gerektireceği için yapılmadı. Okuma hatasında güven listesi boş başlar ve hata `RuntimeHealth.panel_trust_error` alanında döner. Sağlık şeridinde gösterimi T13'e aittir.
- Kalıcılık SQLite migration 004 `panel_trust` tablosundadır. İleri migration ve v3 yedeğinden dönüş test edilir.
- Geri almada yeni olaylar hemen `ObservedOnly` olur. O yapılandırmanın oturumları silinmez, `LastKnown` olur ve "Bağlantıya güven geri alındı · son bilinen durum, artık güncellenmiyor" metni gösterilir. Açık bildirimler kalır ve kullanıcı tarafından yönetilir.
- Runtime güven listesini yeniden başlatmadan değiştirebilir (`replace_panel_trust`). Bu değişiklik ayrı review alır. `unsafe` kullanılmaz.

### T2c uygulaması (sözleşme sürümü 2)

- Sözleşme `klauvie-integrations::contract` modülündedir: `CAPABILITY_CONTRACT_VERSION = 2`, `production_allowed(provider, surface, capability)`. Sürüm 2, VS Code paneli için Claude'da `Stop`, `Write`, `PermissionRequest` ve `AskUserQuestion`'a, Codex'te `Stop` ve `CodexRequestUserInput`'a izin verir (Codex `PermissionRequest` kapalıdır). CLI yüzeyleri hiçbir şeye izin vermez. Sürüm 1'de kayıtlı onaylar otomatik genişlemez, yeni yetenekler için yeniden onay gerekir.
- **Sürüm 3 (KL-014G.3, 17 Aralık 2026).** Claude VS Code panelinde `Subagents` açıldı. Kanıt: hook onarımıyla eklenen `SubagentStart` ve `SubagentStop` grupları, bu oturumdan başlatılan gerçek bir alt ajan için ana oturumun kimliği ve ajan kimliğiyle geldi. `SubagentStop`, ana tur sürerken `ObservedOnly` bir `Stop` olarak saklandı, yani yanlış bitiş üretmedi. Sürüm 2 onayları kendiliğinden genişlemez. `Subagents` kullanıcı yeniden onaylayınca etkin olur. Codex `Subagents` ve iki sağlayıcıda `Interrupt` bu sürümde kapalıydı.
- **Sürüm 4 (KL-014G.3, 23 Aralık 2026).** Codex VS Code panelinde `Subagents` açıldı. Kanıt: sahibin iki gerçek Codex turunda dört alt ajanın başlangıcı ve bitişi, ajan kimliğiyle ve ana oturumun kimliği altında geldi; ana `Stop` ayrı geldi. Sürüm 3 ve öncesi onaylar kendiliğinden genişlemez. `Interrupt` iki sağlayıcıda da kapalı kalır.
- **Sürüm 5 (23 Aralık 2026, güncel sürüm).** `Interrupt` iki sağlayıcının VS Code panelinde de açıldı. Sürüm 4 ve öncesi onaylar kendiliğinden genişlemez. Kanıt [PROVIDER_COMPATIBILITY.md](PROVIDER_COMPATIBILITY.md) belgesindedir.
- `RuntimeHost::approve_panel_trust` açık kullanıcı onayı, aynı yapılandırmanın `HealthCheck` sonucunun `Verified` olması ve her yeteneğin sözleşmede izinli olması koşullarını arar. Bir koşul eksikse tipli `TrustRejection` döner ve hiçbir kayıt yazılmaz. Sessiz daraltma yapılmaz. Aynı anahtarın onayı yenilenirse eski kaydın yerini alır.
- `revoke_panel_trust` önce canlı listeyi daraltır, sonra SQLite'tan siler. Depo hatası olursa güven bu çalışma için geri alınmış kalır ve hata yeniden denenmek üzere döner. Kuyruktaki işler yazıcıda yeniden değerlendirilir. Güven dışı kalan anahtarların oturumları `LastKnown` olur, durumları ve bildirimleri korunur.
- Başlangıçta her kayıt için bir `PanelTrustStatus` üretilir: `Valid`, dizin artık aynı kimliği vermiyorsa `NeedsReapproval`, bilinmeyen yetenek veya kodlama varsa `Unreadable`. Sözleşmenin artık izin vermediği yetenek `withdrawn` listesinde görünür ve etkisizdir.
- Güven değişikliğinin tek giriş noktası bu iki API'dir. Bakım kuyruğundaki güven işlemi `MaintenanceAction::PanelTrust(PanelTrustChange)` biçimindedir. `PanelTrustChange` alanı crate dışına kapalıdır, bu yüzden crate dışındaki kod (`EventCoordinator::request_maintenance` dahil) bu işlemi oluşturamaz. Bu bir `compile_fail` doctest'iyle korunur. Genel `maintenance()` çağrısı bu işlemi yine `ApprovalRequired` ile reddeder.
- **Bağlantı doğrulaması güvenden bağımsızdır.** Yapılandırma kimliği taşıyan her `Stop`, güvenilsin ya da güvenilmesin, alıcıda bir `PanelDelivery` makbuzu bırakır. Güvenilmeyen olay yine `ObservedOnly` işlenir: durum değişmez, bildirim üretilmez. `RuntimeHost::panel_delivery(&Configuration)` yalnızca o yapılandırmanın son makbuzunu verir (en fazla 64 yapılandırma tutulur, en eskisi düşer). Makbuz `ConnectionEvidence::from_confirmed_panel_delivery` ile kanıta, kanıt `HealthCheck` ile `Verified` sonucuna dönüşür. Makbuz, kanıt ve `Verified` sonucu güven vermez.
- `HealthReport` kontrol edilen yapılandırmanın kimliğini taşır. Alan crate dışına kapalıdır. `HealthReport::verifies(&Configuration)` yalnızca aynı yapılandırmanın `Verified` sonucu için doğrudur. `approve_panel_trust` başka bir yapılandırmanın veya kimliksiz bir raporun sonucunu `HealthNotVerified` ile reddeder.
- Coordinator'ın güven kapısı `(sağlayıcı, configuration_id, yetenek)` üçlüsüyle çalışır. Kuyruktaki her iş yazıcıda olayın yeteneğine göre yeniden değerlendirilir. Bu kural geri almada da yeteneklerin daraltılmasında da geçerlidir. Panel yeteneği olmayan olaylar (ör. `SessionStart`, `SessionEnd`) kapının açık olduğu durumda da yalnızca gözlemlenir. Bunlar zaten panel kanıtı olarak sayılmaz.

### T2b.1 durumu

**T2b.1, MVP kapsamı açısından tamamlandı (sahip onayı, 10 Aralık 2026).** Doğrulanan: Claude VS Code için `Stop`, `Write`, `PermissionRequest`, `AskUserQuestion` ve yaşam döngüsü; Codex VS Code için `Stop` ve P2. Doğrulanmamış olarak kalanlar (backlog): Codex `PermissionRequest` ve Claude CLI yüzeyi. Bunlar sözleşmede izinli değildir. Codex soru bildirimi sonradan canlı doğrulandı ve VS Code paneli için açıldı.

- Claude VS Code canlı testi 9 Aralık 2026'da yapıldı: teslim ve bildirim üretimi VERIFIED, durum yaşam döngüsü NOT VERIFIED. Codex VS Code canlı testi 10 Aralık 2026'da yapıldı: `Stop` için teslim, P2 bildirimi ve `ReadyToReview` durumu VERIFIED, Codex P1 doğrulanmadı.
- **Düzeltme ve ikinci canlı test (10 Aralık 2026).** Sahip iki asgari düzeltmeyi onayladı: (1) `PermissionRequest(AskUserQuestion)` artık yalnızca etkinlik gözlemidir, ikinci P1 üretmez. Bağımsız izin istekleri (diğer araçlar, bilinmeyen veya araçsız) P1 üretmeye devam eder. (2) Claude `prompt_id` değeri opak `TurnId` olarak taşınır. `NeedsAttention`, yalnızca dikkati açan turla aynı turun `Stop` olayıyla kapanır. Tur eksik veya eşleşmiyorsa durum kilitli kalır (güvenli varsayılan). Sırası belirsiz `Stop` koşulsuz temizlemez. Canlı sonuç: izin koşusunda tek `Permission` P1 ve `Stop` sonrası `ReadyToReview`; `AskUserQuestion` koşusunda tek `Question` P1 ve `Stop` sonrası `ReadyToReview`. 0 taşıma hatası. Bu sonuçla sözleşme sürümü 2'ye geçildi.
- **Bilinen sınırlar:** Onaydan sonra dikkat, turun sonundaki `Stop`'a kadar sürer (tur ortasında kapanmaz). Kullanıcı turu keserse `Stop` çalışmaz; `Interrupt` onayı varsa dikkat o anda kapanır ve kart "Durduruldu" der, yoksa sonraki ana turda kapanır (aşağıdaki nota bakın). `attention_turn` kalıcıdır (migration 005, `session_attention_turns`); her olayda durum DB'den yeniden kurulsa da aynı turun `Stop`'u dikkati kapatır. Tur bilgisi kaydedilmemiş eski satırlar tahmin edilmez ve kilitli kalır. Dikkatten önce gelen aynı turun `Stop`'u o dikkati kapatmaz (`PermissionRequest` hook'u diyaloğu beklettiği için olası sayılmıyor).
- Sentetik ön kontrol: Release forwarder, izole Claude yapılandırma kimliği ve `panel_receiver --trust-claude-panel` ile `UserPromptSubmit`, `PreToolUse(AskUserQuestion)`, `PermissionRequest`, `PostToolUse(Write)` ve `Stop` sırayla gönderildi. 5 kayıt teslim edildi ve beklenen türlere normalize edildi. Bildirimler P1, P1 ve P2 olarak üretildi. Sıfır taşıma hatası vardı. Bu sonuç canlı kanıt değildir.
- **Çözülmüş çelişki (tarihçe).** Claude olayları güvenilir sağlayıcı sırası taşımaz (`Unsequenced`). Mevcut state machine ve PROVIDER_COMPATIBILITY "Durum ve bildirim sözleşmesi" gereği sırası belirsiz `Stop`, bekleyen müdahaleyi temizlemez. Sırası belirsiz ikinci soru veya izin de ilkinin üzerine yazmaz. Ön kontrolde son durum `ReadyToReview` yerine `NeedsAttention(Question)` kaldı, `ReadyToReview` bildirimi yine üretildi. Bu yetenekler production'a alınırsa izin veya soru görmüş her Claude oturumu cevaplanıp bitse bile kalıcı olarak "Bekleyen" bölümünde kalır. Yukarıdaki T2b.1 beklenti tablosundaki "`Stop` → `ReadyToReview`" satırı bu kuralla çelişir. Canlı test bu çelişkiyi gerçek panelde doğruladı. Sahip, sırası belirsiz `Stop`'un bütün bekleyen müdahaleleri koşulsuz temizlemesini reddetti. Aynı oturum ve tura ait açık çözüm kanıtına dayanan bir düzeltme state machine sözleşmesini değiştirir ve ayrı onay gerektirir.

### Açık konular (backlog)

Bütün projenin güncel listesi [BACKLOG.md](BACKLOG.md) dosyasındadır. Aşağıdakiler bu bölümün ayrıntı notlarıdır.

- Codex P1 (izin/soru bildirimi) canlı doğrulanmadı. Codex `PermissionRequest` sözleşmede kapalı; Codex soru (`CodexRequestUserInput`) VS Code panelinde açık.
- Claude CLI yüzeyi doğrulanmadı. Sözleşmede CLI hiçbir yeteneğe izin vermez.
- Çözümlenmiş P1 bildirimleri, bildirim geçmişinde güncel bekleme durumu gibi gösterilmemeli. Masa ve çekmece düzeltildi (PR #10), geçmiş listeleri ve diğer yüzeyler ayrıca gözden geçirilmeli.
- LastKnown oturumlarının post-it gösteriminde güncellik uyarısı eksik.
- 005 öncesi takılı kalmış, TurnId bilgisi olmayan oturumların güvenli toparlanması. Tahmin yapılmaz. Aday: saklı tur yokken gelen yeni sırasız dikkatin turunu benimsemek (ayrı onay gerektirir).

- Claude'da izin onayı sonrası dikkat turun ortasında kapanmaz; turun `Stop`'unu bekler. Hook belgeleri diyalog çözümü için olay sunmuyor.
- Kesilen turun dikkati (23 Aralık 2026, KL-014G.3): başka bir ana turun doğrulanmış sorusu veya izni eskisinin yerini alır. Başka bir ana turun `Stop`'u da, Claude "çalışan iş yok" (`background_tasks` boş) diyorsa eskisini kapatır. Tur bilgisi veya iş listesi yoksa ya da olay bir alt ajandan geliyorsa dikkat açık kalır. Codex iş listesi bildirmediği için orada yalnızca yeni soru kuralı geçerlidir. Kesildikten sonra yeni tur başlamazsa dikkat, sahip `Interrupt` olayını onaylamadığı sürece kalır; onaylıysa kesinti olayı o turun dikkatini kapatır.
- `attention_turn` migration 005 ile kalıcıdır; durum değişince veya oturum silinince satırı da silinir. Biten ve durdurulan turun kimliği durum sürdükçe kalır. Tur bilgisi olmayan (005 öncesi) dikkat satırları tur eşleşmesi olmadan kapanmaz.
- `Notification(permission_prompt)` hâlâ yalnızca gözlemdir. Bağımsız izin isteğinin ikinci kez (hem `PermissionRequest` hem `Notification`) bildirilmesi bu yüzden engellenmiştir.

- Güven geri alınırken yazıcının zaten aldığı bir batch için geri çekme yolu (`finish_batch`) kodda vardır ama deterministik bir testle sınanmadı.
- `klauvie-storage` içindeki `Storage::upsert_panel_trust` ve `delete_panel_trust` crate dışına açıktır. Runtime çalışırken bu depoya yalnızca coordinator erişir. Ancak veritabanını kendisi açan bir kod, kayıt yazıp bir sonraki başlangıçta güven üretebilir. Bugün tek production yolu `RuntimeHost` üzerindendir. T9'da `klauvie-app`'in SQLite'a doğrudan erişmediği bir testle korunmalıdır.

## Güvenlik

**CSP (production):**

```text
default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; media-src 'self';
connect-src 'self' blob: ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'
```

- KL-014G eklemeleri, deneyle bulunmuş en dar hâlidir. `connect-src 'self'`: Vie'nin paketli GLB modeli `fetch` ile okunur. `blob:`: GLTFLoader modelin gömülü dokularını `blob:` URL'leriyle açar; `'self'` tek başına 4 ihlal üretti, `'self' blob:` ile 11 doku ihlalsiz yüklendi (`img-src` değişmedi). `media-src 'self'`: yerel ses satırları. Harici origin, joker, `unsafe-eval` veya `unsafe-inline` eklenmedi; `csp.test.ts` bunu sabitler.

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

- Marka işareti dört yapraklı yoncadır (`src/assets/brand/`). Uygulama ikonları aynı yapraktan `npm run icons` ile üretilir: 16–32 px boylarında yapraklar tek renk ve aralarında iki tam piksel vardır, 48 px'ten itibaren her yaprağın kendi tonu görünür. ICO'nun ilk kaydı 32 px'tir, çünkü Tauri pencere ve tepsi ikonunu oradan alır.
- Sağlayıcı işaretleri Klauvie'nin kendi çizimleridir (`components/ui/ProviderMark.tsx`): Claude Code için konuşma balonu, Codex için `< >` taşıyan yumuşak kare. Anthropic veya OpenAI logosu değildirler, dış çizgileri ve işaretleriyle de ayrılırlar ve sağlayıcının adı her yerde yanlarında yazar. Yonca ile iki işaret KL-017'de geçici olarak seçildi, son onay ürün sahibindedir.
- Production derlemesinde sahte oturum, fixture veya demo paneli yoktur. `dist` taraması bunu denetler.

## Bildirim merkezi (KL-011)

Bildirimler için ayrı bir kenar çubuğu sayfası yoktur: Oturumlar ekranı Klauvie'nin dikkat merkezidir. Oturumlar başlığındaki **zil** düğmesi, sağlayıcı seçiciden bağımsız tüm okunmamış bildirimleri (okunmamış ve kapatılmamış) rozet olarak taşır; ekran okuyucu "Bildirimler, N okunmamış bildirim" okur. Zil geçmişi, ayrıntı çekmecesiyle aynı yuvada bir **çekmece** olarak açar; iki çekmece aynı anda açık olmaz (zil oturum çekmecesini, satırdan oturum açmak geçmişi kapatır). Esc veya × kapatır. Sağlayıcı seçici yalnızca Oturumlar ekranındadır.

- **Liste.** Gerçek geçmiş Bugün, Dün ve daha eski günlere göre gruplanır (yerel gün, `Intl`). Her satır: sağlayıcı işareti, proje, saat, tür simgesi ve adı, durum metni, tek satırlık içerik önizlemesi ve açılır tam içerik (çekmecedeki `NoteContent`, geçmiş zaman, salt okunur). Proje düğmesi mevcut ayrıntı çekmecesini açar.
- **Sekmeler ve arama (KL-014G.2 ile değişti).** İki sekme vardır: **Yeni** (okunmamış ve kapatılmamış) ve **Geçmiş** (okunmuş *veya* kapatılmış; `CenterStatus::Earlier` = `ReadFilter::ReadOrDismissed`). Eski Tümü / Okunmamış / Okunmuş / Kapatılmış sekmeleri, sağlayıcı, proje, tür ve tarih filtreleri ile "Tüm geçmiş işlemleri" menüsü kaldırıldı. Proje adı ve içerikte arama kalır (250 ms gecikmeli). Her değişiklik pencereyi 50'ye sıfırlar. "Daha fazla göster" 50'şer artırır, 500'de durur ve bunu söyler.
- **Oturuma git.** Her satırda, iki sekmede de ve satır genişletilmeden görünür. Bildirimle saklanan oturum kimliğini kullanır. Oturum gösterilirse okunmamış bildirim okundu olur; gösterilemezse nedeni satırda yazar ve bildirim değişmez. Seçim korunur. Aynı anda tek bir oturum aranır.
- **Seçim ve toplu işlem.** Tekli ve çoklu seçim, gösterilenlerin hepsi (ara durumlu). Aramayla eşleşen ama yüklenmemiş bildirimler için "Eşleşen N bildirimin hepsini seç" önerilir; seçim sekme veya arama değişince sıfırlanır. Seçim çubuğunda okundu / okunmadı / sil vardır. Kapatma (dismiss) satırlardan ve seçim çubuğundan kaldırıldı; komut ve veri modeli korunur.
- **Kapsam açıkça yazılır.** Seçim eylemleri yalnızca seçilenlere uygulanır. Başlıktaki iki düğme sekmeden bağımsız kapsamını söyler ve onay ister: **Tümünü okundu işaretle** bütün okunmamışları, **Geçmişi temizle** Geçmiş sekmesindeki (okunmuş veya kapatılmış) bütün bildirimleri kalıcı olarak siler.
- **Onay.** Her silme ve her geçmiş ya da eşleşen kapsamlı eylem, etkilenecek kayıt sayısını ve geri alınamayacağını söyleyen bir onay diyaloğu ister (odak Vazgeç'te açılır, Tab içeride kalır, Esc ve dışarı tıklama vazgeçer, odak geri döner). Açık seçime uygulanan okundu, okunmadı ve kapat anında yapılır ve sonucu bir bildirimle (toast) söyler.
- **Güncelleme.** Her değişiklikten sonra Dashboard yeniden okunur; rozet, Vie'nin masadaki notları ve sayaçlar birlikte güncellenir. Ekran `dashboard://changed` ile de yeniden okur. Oturumlar ve ajan durumları değişmez.
- **Boş durumlar** Vie'nin dilindedir (hiç not yok, aramaya uyan yok, hepsi okundu...). Metinlerin hepsi `center.*` anahtarlarıyla TR/EN'dir. Dar pencerede (560 px altı) satır eylemleri metnin altına iner.
- KL-014G.2 eklemeleri (otomatik okundu, genişlik ayarı, masa kuralı) aşağıdaki KL-014G.2 bölümündedir.


## Masaüstü popup bildirimleri (KL-012)

**Ne zaman çıkar.** Doğrulanmış yeni P1 soru ve izin istekleri ile doğrulanmış yeni P2 `ReadyToReview` olayları. Eski kayıtlar, LastKnown, başlangıç anlık görüntüsü ve normal etkinlik olayları popup üretmez: kuyruk yalnızca çalışan runtime'ın canlı bildirimlerinden beslenir ve uygulama yeniden açılınca boştur. Aynı makbuz iki kez çıkmaz (son 128 makbuz hatırlanır). Gösterilmeden önce çözülen P1 (ajan artık beklemiyor), okunmuş ya da kapatılmış bildirim kuyruktan sessizce düşer. Veritabanı sorgusu hata verirse hiçbir şey gösterilmez. `Stop` hiçbir yerde "tamamlandı" diye sunulmaz; yalnızca "incelemeye hazır" denir. PanelTrust ve sağlayıcı yetenek sözleşmeleri değişmedi; Codex PermissionRequest kapalı kalır.

**Yaşam döngüsü ve sunum ayrıdır.** `klauvie-app::popup::PopupDirector` saf bir durum makinesidir (zamanı dışarıdan alır, pencere bilmez). Sabitler: kuyruk 8, P1 (soru ve izin) 10 sn, P2 8 sn, P2 daha önemli bir popup tarafından araya girilirse en az 2 sn, işaretçi ayrıldıktan sonra en az 3 sn, popup'lar arası 500 ms. P1 her zaman P2'den önce, aynı öncelikte sırayla gelir. İşaretçi üzerindeyken süre durur, ayrılınca kalan süreyle (en az 3 sn) devam eder. Durdurma bir **kira**dır (12 sn): işaretçi hareket ettikçe arayüz kirayı yeniler (en fazla 2 sn'de bir). `pointerleave` hiç gelmese bile (odak almayan WebView2 penceresinde olabilir) kira dolunca geri sayım kendiliğinden sürer; arayüz ayrıca `mouseleave`, `blur`, `pointercancel` ve gizlenmede bırakır. Böylece popup sonsuza dek açık kalamaz. Süre dolması, X ve hold bildirimi okundu ya da kapatıldı yapmaz; yalnızca **Bildirimi aç** okundu yapar (aşağıya bakın). Popup kapanırken pencere önce gizlenir sonra yok edilir (yok etme hata verirse gizli pencere sonraki popup için yeniden kullanılır). Tauri kabuğu (`src-tauri/src/popup.rs`) yalnızca `PopupEvent::Show`/`Hide` olaylarını pencereye çevirir. Vie sonradan `Popup` bileşeninin `mascot` yuvasına ve `data-priority`/`data-kind` özniteliklerine bağlanır; yaşam döngüsünü etkileyemez.

**Pencere.** Frameless, her zaman üstte, görev çubuğunda görünmez, odak almaz (`focused(false)`, `focusable(false)`: Windows'ta `SW_SHOWNOACTIVATE` ve `WS_EX_NOACTIVATE`). Boyut 372×124 mantıksal piksel, kenar boşluğu 16. Konum imlecin bulunduğu monitörün (yoksa birincil) **çalışma alanının** sağ altıdır; görev çubuğu, ölçek (DPI) ve çoklu monitör bu yüzden hesaba girer. Giriş kısa bir kayma (180 ms); `prefers-reduced-motion` ile 120 ms solma.

**Pencereyi yeniden kullanmak yerine oluştur ve yok et.** Boşta ikinci bir WebView tutmak istenmedi. WebView2 süreci ana pencereyle paylaşıldığı için yeni pencere açmanın maliyeti küçüktür; popup yokken sıfır ek kaynak, sıfır animasyon, sıfır zamanlayıcı vardır ve tray modu performansı etkilenmez. KL-014G ile pencere, çıkış animasyonu için yok edilmeden önce 800 ms bekler (aşağıdaki Vie bölümü).

**Ana pencere görünürken popup yok.** Ana pencere ekrandaysa (görünür ve küçültülmemiş) masaüstü popup'ı oluşturulmaz; uygulama içi bildirimler normal çalışır. Kabuk `CloseRequested`, `Resized`, `Focused`, `show_main` ve başlangıçta durumu `RuntimeService::popup_suppress` ile servise bildirir. Bastırma başlayınca açık popup ve bekleyen kuyruk kapanır; ana pencere yeniden gizlenince eski popup'lar **tekrar gösterilmez** (bastırılırken gelen bildirimler yalnızca görülmüş sayılır). Hiçbir bildirim kaydı silinmez. Tepsi ya da küçültülmüş durumda popup'lar çalışır. Küçültme algısı Tauri `Resized` olayına dayanır ve gerçek Windows'ta doğrulanmalıdır.

**Gizlilik.** Popup yalnızca tür başlığı ("{sağlayıcı} bir soru soruyor"), proje adı ve "+N bildirim daha bekliyor" gösterir. Soru, seçenek, komut ve diğer içerik yalnızca ana uygulamadaki ayrıntıdadır. CSP gevşetilmedi; `popup.html` ikinci bir Vite sayfasıdır ve `check:dist` onu da satır içi betik, stil ve uzak URL için tarar.

**Açma.** "Bildirimi aç" ana pencereyi (tray'de gizliyse) öne getirir, Oturumlar ekranında Bildirimler çekmecesini açar (açık oturum çekmecesinin yerine), filtreleri ve aramayı sıfırlar, **taze** bir okuma bekler, satırı bulur (gerekirse en çok 4 pencere büyütür), genişletir, odaklar ve 3,2 sn vurgular. Bildirim artık listede değilse bunu söyler. Servis, gösterilen makbuzu açarken yalnızca **o** makbuzu okundu işaretler (en iyi çaba; işaretleme başarısız olsa bile açma sürer ve bildirim okunmamış kalır). Normal revizyon yolu kenar çubuğu sayacını, Bildirim Merkezi'ni ve Vie'nin masa notlarını günceller. X, süre dolması ve hover okundu yapmaz.

**Oturuma git.** Popup, bildirimin oturumunu ana pencereyi açmadan VS Code'da gösterir (`popup_go`). Pencere ve sohbet, aşağıdaki "Oturuma git" kurallarıyla kanıtlanır.
- Arama sürerken popup kapanmaz (en çok 30 sn; başarılı yanıt gelince hemen kapanır), düğmeler kapalıdır, X çalışır.
- Oturum gösterilirse popup kapanır ve yalnızca o bildirim okundu olur. Gösterilemezse nedeni popup'ta yazar, popup en az 8 sn daha kalır ve bildirim okunmamış kalır.
- Popup yalnızca bu anda odak alır: Windows, başka bir pencereyi öne getirme hakkını odaktaki uygulamaya verir. Odak, doğru pencere kanıtlandıktan sonra alınır ve hemen VS Code'a geçer.
- Plan limiti bildirimlerinde bu düğme yoktur; onların oturumu yoktur.

**Bilinen sınırlar.**
- Popup odak almadığı için klavyeyle (Tab, Esc) ulaşılamaz; fare ile kapatılır ya da açılır. Süre dolunca (P1 10 sn, P2 8 sn) kendiliğinden kapanır.
- Çıkış animasyonu KL-014G ile eklendi (aşağıdaki Vie bölümüne bakın).
- Tam ekran uygulama / Odak Yardımı algılaması yoktur.
- Pencere davranışı (odak çalmama, çalışma alanı, çoklu monitör, karışık DPI) otomatik testlerle değil, gerçek Windows'ta doğrulanmalıdır; bkz. test durumu raporu.

## Vie entegrasyonu (KL-014G, kabul edildi)

**Popup sahnesi.** Popup penceresi panelden büyüktür: 556×152 mantıksal piksel, saydam ve gölgesiz. Panel (372×124) sağ alt köşededir, Vie solundaki 184 px'lik ve üstündeki 28 px'lik saydam şeritte durur. Bu sayılar `popup.rs` (`VIE_LEFT`, `VIE_TOP`) ile `src/vie/popupPlan.ts` arasında aynıdır; `popupPlan.test.ts` Rust dosyasını okuyup eşitliği denetler. Soru ve diğer dikkat istekleri A02 ile gelir: Vie sağdan girip paneli çeker, panelin yolu manifestteki `panel.offsetPx` izinden kare kare Vie'nin klip zamanına bağlı okunur. İzin A04, inceleme R01 kullanır; A03 hiçbir zaman kendiliğinden oynamaz; A05 yalnızca plan limiti gerçekten dolduğunda oynar (KL-014G.3). Panel modeli en çok 600 ms bekler, sonra kendi başına görünür. Popup da `compileFirst` kullanır: shader'lar derlenirken sayfa yanıt verir ve bu sınır gerçekten tutulur. Üzerine gelmek girişi 3 kat hızlandırır; panelin düğmeleri her an çalışır. Azaltılmış hareket ya da kapalı 3D'de duruş veya hareketsiz resim gösterilir.

**Hareketsiz resim 3D ile aynı yerdedir.** 3D kapalıyken gösterilen resim Vie'nin sahnedeki boyutunda ve konumundadır. WebGL bağlamı kaybolursa masada da popup'ta da bu resim görünür, popup'ta panel hemen yerine oturur; bağlam geri gelince 3D sürer. Tek WebGL bağlamı kuralı değişmedi.

**Popup başlığı kesilmez.** Başlık popup'ın asıl mesajıdır; sığmazsa ikinci satıra geçer (KL-014G.4). `e2e/popup.spec.ts` bütün türleri iki dilde ölçer.

**Kapanış.** Popup kapanırken kabuk önce `popup://closing` olayını yollar ve pencerenin fare girdisini kapatır, 800 ms sonra pencereyi yok eder. Bu sürede Vie çıkış klibini oynar ve panel solar. Yeni bir popup gelirse sayaç (`GENERATION`) eski kapatmayı iptal eder. Pencere görünmüyorsa veya olay gönderilemiyorsa hemen kapatılır.

**Ses.** Soru, izin, incelemeye hazır ve plan limiti bildirimleri seslendirilir; ilk kurulumun üç satırı ayrıdır ([ONBOARDING.md](ONBOARDING.md)). Ana ses %35. Bir makbuz bir kez seslendirilir (pencereler arası `localStorage` kaydı); aynı anda iki satır çalmaz. Sıra ve sahiplik kuralları aşağıdadır (KL-016B). Takma ad hiçbir zaman seslendirilmez. Ses kayıtları (`src/assets/vie/voice-local/`) git'e girmez ve yalnızca yerel geliştirme içindir; lisans doğrulanmadan dağıtılamaz. `check:dist`, `dist` içinde ses dosyası veya ses yolu bulursa hata verir. Yerel kayıtlar varken üretilen bir derleme bu yüzden bilerek başarısız sayılır.

**Ses sırası (KL-016B).** Vie'nin sesi hangi ekranın açık olduğuna bağlı değildir.

- **Tek yüzey.** Her canlı duyuru tek yere gider: ana pencere ekrandaysa `notice://live` ile ona, değilse popup'a. Kararı Rust verir (`PopupDirector::push`), bu yüzden iki pencere aynı duyuruyu seslendiremez. Uygulama yeniden açılınca saklanan eski bildirimler bu yoldan geçmez.
- **Tek sahip.** Ana pencerede sırayı `vie/announcer.ts` tutar ve `App` içindeki kabukla birlikte yaşar: Oturumlar, Geçmiş, Ayarlar, Entegrasyonlar ve bildirim merkezi açıkken aynı sıra çalışır. Masadaki Vie ekrandaysa satır onun hareketine denk gelir; değilse satır hemen başlar. Ekrandan ayrılmak sesi kesmez. İlk kurulum açıkken duyuru seslendirilmez.
- **Kurallar** (`vie/voiceQueue.ts`): soru ve izin, limit doldu, %90, incelemeye hazır, %75, limit yenilendi. En çok 4 duyuru bekler, 20 sn'den uzun bekleyen düşer. Aynı limitin yeni eşiği eskisinin yerine geçer; aynı sağlayıcıdan bekleyen "incelemeye hazır" satırları birleşir. Okunan, kapatılan, yanıtlanan veya aynı oturumdan yenisi gelen bildirim sıradan çıkar. Pano listesi yalnızca hâlâ masada durabilecek bildirimleri taşır; bu yüzden bildirimden **sonra** istenen bir görünümde yer almayan bildirim de sıradan çıkar (sağlayıcı süzgecinin gizledikleri hariç). Limit duyuruları bu listede yoktur ve bu kuraldan etkilenmez.
- Ses kapatılınca çalan satır da sıra da hemen susar; ses düzeyi çalan satıra da uygulanır. Çalınamayan bir dosya yalnızca kendi satırını atlatır.

**Limit sesleri (KL-016C).** Yeni bir ölçüm ya da sorgu yoktur; ses, var olan limit duyurusunun satırıdır.

- `limitReached` "doldu", `limitRenewed` "yenilendi" satırını söyler. `limitWarning` tek türdür; %75 ve %90 satırı sağlayıcının bildirdiği gerçek orandan (`limit.used`) seçilir.
- Hangi eşiğin ne zaman duyurulacağına Rust karar verir (`UsageNotice::decide`, `usage_notices` tablosu): hesap, sağlayıcı, pencere (5 saatlik, haftalık) ve dönem başına birer kez, yalnızca en yüksek yeni eşik, yeniden başlatmada tekrar yok. "Yenilendi" için önceki dönemde uyarı verilmiş ve sağlayıcının yeni dönemi bildirmiş olması gerekir. Hesap sorgusu, açık pencere yokken sıfırlanma zamanı vermez; o durumda sıfırlanma zamanı geçtikten sonra okunan **daha düşük** değer kanıttır. Yalnızca zamanın geçmesi hiçbir zaman yetmez.
- `Stop`, genel API hatası ya da bağlantı hatası limit duyurusu üretmez, bu yüzden A05'i ve "doldu" satırını başlatamaz.
- **Popup cümleyi kesmez.** %90 satırı 5,5 sn'ye kadar sürer ve P2 popup'ın 8 sn'sine Vie'nin girişiyle birlikte sığmıyordu. Vie konuşurken popup, fare üzerindeymiş gibi tutulur (`usePopupHold`, `popup_hold`); 12 sn'lik kira süresi değişmedi.

**Ağız ve ses ayarları (KL-016D).**

- **Ağız sesi izler, ses ağzı beklemez.** Ağız açıklığı her karede kaydın çaldığı andan (`audio.currentTime`) ve o kaydın kendi zarfından okunur; satır bitince ya da kesilince ağız kapanır. Vie cümlenin ortasında sahneye gelirse (Ayarlar'dan Oturumlar'a dönüş, küçültülmüş pencerenin açılması) `useVieStage`, çalan satırı `playingLine()` ile alır ve ağız kaldığı yerden katılır.
- **Konular.** `voice` ana anahtardır. `voiceRequests`, `voiceReviews`, `voiceLimits` ve `voiceSetup` yalnızca onu daraltır; hiçbiri kapalı sesi açamaz. Eski kayıtta bu alanlar yoktur ve açık sayılır; `voice` ile ses düzeyi olduğu gibi kalır. Konusu kapatılan satır çalıyorsa hemen susar. "Örnek dinle" yalnızca ana anahtara bakar.

**Bilinen sınırlar.** A02 çekişi panelin yerine oturmasını yaklaşık 2 sn geciktirir. Vie gelirken ve giderken pencere tüm alanını korur; bu kısa sürelerde saydam alan tıklamayı alır (KL-014G.1, aşağıda). Odak almayan popup'ta ses kendiliğinden başlar; bu, gerçek uygulamada doğrulandı (KL-016E).

## KL-014G.1 kararlılık ve arayüz düzeltmeleri (kabul edildi)

**Popup'ın saydam alanı tıklamayı geçirir.** CSS `pointer-events` yalnızca pencerenin zaten aldığı tıklamaya ne olacağını seçer; Windows saydam pencerenin her pikselini pencereye sayar. Çözüm yereldir: Vie yerine oturunca sayfa `popup_settled` komutunu çağırır ve kabuk pencereye bir *pencere bölgesi* (`SetWindowRgn`) verir: yuvarlak köşeli panel (`.pop` ile aynı 8 px) ile Vie'nin durduğu köşe. Bölgenin dışındaki tıklamalar alttaki uygulamaya gider. Vie gelirken ve giderken pencere tüm alanını korur ki yolu kırpılmasın. Şekil `popup.rs::settled_shape` içinde, ölçek (DPI) çarpanıyla fiziksel piksele çevrilerek hesaplanır ve birim testlidir. `popup_settled` yalnızca `popup` yeteneğindedir; ana pencereye verilmez.

**`unsafe` istisnası (sahip onayı, 2026-12-15).** Bölge Win32 GDI/User32 çağrısı gerektirir. `klauvie-desktop` crate'i `#![deny(unsafe_code)]` ile kalır; tek istisna `src-tauri/src/region.rs` içindeki Windows'a özel `native` modülüdür (`#[allow(unsafe_code)]`). Her `unsafe` bloğu bir `SAFETY:` notu taşır. Bölge tutamağı bir `Drop` sahibinde tutulur, `SetWindowRgn` başarılı olunca sahiplik sisteme geçer. Bütün hatalar `RegionError` olarak döner ve pencere eski şeklini korur. Yeni bağımlılık eklenmedi. Diğer sistemlerde modül hiçbir şey yapmaz.

**Popup'ta eski başlık çubuğu çizilmez (#61, sahip onayı 2026-12-26).** Bölgesi olan bir pencerenin çerçevesini Windows eski yöntemle çizer. Popup'a tıklanınca ya da "Oturuma git" odağı alınca, dekorasyonsuz pencerenin saydam alanında "Klauvie" yazılı eski tip bir başlık çubuğu görünüyordu. `region.rs::without_frame` pencereye bir alt sınıf (`SetWindowSubclass`) bağlar: `WM_NCPAINT` yanıtlanır ama çizilmez, `WM_NCACTIVATE` belgelenmiş `lParam = -1` ile "yeniden boyama" denerek iletilir. Odak olayları değişmez. Pencerenin başlık stilini (`WS_CAPTION`) silmek ya da odaktan önce bölgeyi kaldırmak yetmedi. İkisi de ölçüldü.

**Vie poz düzeltmeleri (çalışma anında).** GLB dosyaları değişmez. `src/vie/poseCorrection.ts`, mikser her güncellendikten sonra pati kemiklerinin kendi ekseni etrafındaki dönüşünü 100°'de sınırlar. A02'de patinin "çubuk ve top" gibi incelmesi bu yüzden görünmez; nötr V5 anatomisi aynıdır. E10 gıdıklamada yarı kapalı Happy göz biçimi parıltısız, donuk bir göz veriyordu. Bu klipte Happy ağırlığı yumuşak bir eşikle (0,35–0,65) ya açık ya mutlu göze yuvarlanır (`snapHappy`). Bilerek kısmi Happy kullanan diğer klipler etkilenmez.

**Masa notları.** Görünen notlar aynı genişlikte, üstleri aynı hizada ve aynı yükseklikte. Metin üç satırla kesilir, tamamı ayrıntı panelindedir. Renk tür veya sağlayıcı bildirmez: her not makbuzundan kendi tonunu alır. Masada aynı tonu taşıyan daha önceki bir not varsa sıradaki boş tonu alır (`lib/paper.ts::deskTones`). Masa, oturum kartı ve ayrıntı paneli bu eşlemeyi `PaperTonesContext` ile paylaşır. Bir not, yalnızca çakıştığı not masadan ayrılınca renk değiştirebilir.

**Bekleyen bildirim şeridi ve zil aynı sayıyı söyler.** `SilentPendingSummary` açılışta bir kez alınır ve kapatılmamış bütün bildirimleri sayar; okunmuşlar da dahildir. Zil ise canlı olarak okunmamış ve kapatılmamış olanları sayar. Böylece şerit 20, zil 19 diyebiliyordu. Şerit artık çalıştırma başına bir kez görünme kararını özetten alır; sayısını ise zil ile aynı görünümdeki `unreadTotal` verir. Okunmamış kalmayınca şerit gizlenir. Okundu, kapatıldı ve çözüm anlamları değişmedi.

**Bağlantı denetimi yeniden başlatmadan sonra.** Onaylar kalıcıdır, bağlantı denetimleri değildir. Çalışma zamanı açılınca ve Entegrasyonlar okununca servis, geçerli onayı olup yakın zamanda denetlenmemiş yapılandırmaları sessizce ve salt okunur biçimde yeniden denetler (`TrustChecks::verify_due`). Onaysız bir yapılandırmadan ilk gerçek teslim gelince de aynı denetim bir kez çalışır; böylece onay, kullanıcı "Yeniden kontrol et" demeden sunulabilir. Onaylı proje klasörleri, o projenin oturumu görünmeden de keşfedilir. Hiçbir onay genişletilmez. Codex `PermissionRequest` ve CLI kapalı kalır.

**Her geçici klipten sonra gerçek REST pozu.** Düşünme, gıdıklama, imleç takibi ve egg ifadeleri kalıcı değildir. Her geçici klip (`A01`–`A07`, `R01`, `E01`–`E11`, `I01`–`I03`) çıkış parçasını oynar ve `toBase` ile V5 `REST` klibine döner. Son kare hiçbir zaman boşta poz olarak kullanılmaz. Masa yönetmeni (`src/vie/deskDirector.ts`) bekleyen bir müdahalede Vie'yi artık sürekli `thinkHold` pozunda tutmaz. Bunun yerine aralıklı bir A04 jesti oynatır (`thinkIn` → 2,5 sn `thinkHold` → `thinkOut` → `REST`). Jest bekleme sürdükçe en fazla 90 sn'de bir tekrarlanır (`PENDING_THINK_EVERY_MS`); boşta bakış aralıklarının her birinde düşünmez. Azaltılmış harekette yalnız `REST` ya da uykuda `sleepHold` gösterilir. Gerçek arayüzde 22 önizlemenin her birinden sonra kemik ve morph farkı başlangıç REST'ine göre sıfır çıktı. Ekran görüntüleri piksel olarak aynıdır.

**Ekran dışındaki pencere çizim yapmaz.** WebView2, ana pencere küçültülünce ya da tray'e gizlenince sayfaya `document.hidden` bildirmez. Bu yüzden Vie küçültülmüş pencerede uyku nefesini çizmeye devam ediyordu (yaklaşık 25 sn'de 237 kare) ve GPU bağlamı bırakılmıyordu. Ayrıca ana sayfa, popup'ın seslendirdiği bir bildirimi kendisi de seslendirebilirdi. Kabuk artık ana pencere ekrandan çıkınca WebView denetleyicisini gizler, geri gelince gösterir (`window.rs::sync_on_screen`; Tauri `Webview::hide/show`). Sayfa böylece gizli olduğunu görür; mevcut görünürlük yolu çizimi durdurur, bir süre sonra GPU bağlamını bırakır ve sesi popup'a bırakır. Gerçek uygulamada küçültülmüş ve tray'deki pencerede 0 kare çizildi.

**Çelişki giderildi.** `design/screens/DASHBOARD.md` §14.2 artık sahibin KL-014G.1 talimatıyla uyumludur: Vie kalıcı düşünme pozunda beklemez; A04 geçici bir jesttir ve bitince REST'e dönülür.

**Egg alanı.** Otomatik egg'ler katı sığma kuralını (`fits`) kullanır: Vie'nin yolu ve varsa hayvan ya da kuş, sahnenin içinde kalmalı ve not ya da baloncuğun üstüne binmemelidir. Ayarlar çekmecesi açıkken masa daralır. "Animasyonları dene" önizlemesi bu yüzden daha gevşek bir kural kullanır (`previewSide`): Vie'nin yolunun en az %80'i ve eşlikçinin en az %30'u görünür olmalıdır, eşlikçi ise dikey olarak sahnede kalmalıdır. Sahne notların altına boyanır ve tıklama almaz, bu yüzden önizlemede notlar engel sayılmaz. E06 kuşu Vie'nin kökünden 2,1 m yukarı uçar. 760 px'ten yüksek pencerelerde masa yüksekliği `--desk-vie-h × 2,15 + 30px` olur (`dashboard.css`). Daha kısa pencerelerde kuş otomatik oynamaz ve bir sonraki egg aralığını bekler.

## KL-014G.2 ajan zekâsı, arayüz yenilemesi ve kararlılık (kabul edildi)

Bu bölüm önceki bölümlerle çeliştiği yerde geçerlidir. KL-014G, 23 Aralık 2026'da proje sahibinin kabul testleri ve Vie tasarım onayıyla kapandı. Açık kalan işler [BACKLOG.md](BACKLOG.md) içindedir.

### Ajan yaşam döngüsü ve alt ajanlar

- Claude `Stop` ve `SubagentStop` yükleri, görev kaydına ulaşılabildiğinde `background_tasks` dizisini taşır. Listedeki süren her iş ana oturumu **meşgul** tutar: alt ajan, arka planda çalışan kabuk komutu, monitör, iş akışı ve MCP görevi. Ana ajan durmuş olsa bile "incelemeye hazır" bildirimi, notu, popup'ı ve sesi gelmez. Kart alt ajanlarda "çalışıyor", diğer işlerde "Arka planda iş sürüyor" der. Zamanlanmış görevler (`session_crons`) beklemez. Dizi yoksa kapsam bilinmez ve eski kural (`Stop` → incelemeye hazır) geçerlidir.
- Sağlayıcının bildirdiği devam eden ajanlar oturum başına en çok 8 kayıtla `session_agents` tablosunda tutulur (migration 007). Kart üzerindeki "Ajanlar" düğmesi bunları açar. Bu, "yalnızca doğrulanmış durum" kuralının tek istisnasıdır: kart "çalışıyor" diyebilir, çünkü bu bilgi sağlayıcının kendi raporudur.
- **Arka plan işi ve erken bitiş bildirimi (KL-018.1).** Claude, arka planda komut çalışırken ara mesaj yazınca da `Stop` gönderir. Eskiden kabuk girişleri dikkate alınmıyordu ve bu ara mesajlar bitiş sayılıyordu. Kurallar:
  - Süren iş varken gelen `Stop` bitiş değildir. İş bitince Claude yeni bir tur açar; bildirimi o turun `Stop`u verir. Son alt ajanın veya komutun bitmesi tek başına bildirim üretmez.
  - **Geliştirme sunucusu ve izleyici:** sağlayıcı bir komutun hiç bitmeyeceğini söylemez. 15 dakikadan uzun süredir çalışan bir kabuk, o sırada başka bir iş bitmeden gelen `Stop`ta bağımsız sayılır ve oturumu artık tutmaz. Yaş tek başına karar vermez; zamanlayıcı ve yoklama yoktur.
  - Biten turun kimliği saklanır. Aynı turun yinelenen `Stop`u ikinci bildirim üretmez.
  - Yeni tur başlayınca, `Stop` onaylıysa, eski turun "incelemeye hazır" durumu, notu, popup'ı ve sıradaki sesi geri çekilir. Bildirim geçmişte kalır.
  - Soru ve izin bildirimleri süren işten etkilenmez.
  - **Düz yazıyla sorulan soru:** Claude, arka planda iş sürerken sohbete bir soru yazıp durursa "bir soru soruyor" bildirimi hemen gelir. Hook programı yalnızca son mesajın son paragrafında (altındaki seçenek listesi dahil) soru işareti arar ve Klauvie'ye evet ya da hayır iletir; metin iletilmez, saklanmaz. Adres ve kod içindeki işaretler sayılmaz. Aynı bekleyiş ikinci bildirim üretmez. Cevap yazılınca soru kapanır, iş bitince "incelemeye hazır" ayrıca gelir. Arka planda iş yoksa mesaja bakılmaz, çünkü o `Stop` zaten bildirim verir.
  - **Bu kontrolün kaçırdıkları:** soru işareti olmayan sorular ("Kararını bekliyorum."), mesajın ortasında kalan sorular ve Codex. "Başka bir isteğin var mı?" gibi nezaket soruları da bildirim verir. Birden çok kabuk komutu sürerken biri biterse açık soru masadan kalkar, bildirim merkezinde okunmamış kalır; çünkü Claude'un uyanması kullanıcının cevabından ayırt edilemez.
  - **Ayırt edilemeyenler:** yeni açılmış bir sunucu ile bir derleme (ilk 15 dakikada bildirim gelmez), 15 dakikadan uzun süren ve arada kullanıcının yeni mesaj yazdığı bir derleme (bağımsız sayılır), sürekli açık bir monitör (açık kaldıkça bildirim gelmez) ve `Stop`u engelleyen başka bir hook. Codex arka plan işlerini bildirmez.
- `StopFailure` (rate_limit, billing_error, server_error ...) bir PanelCapability değildir. Bu yüzden yalnızca gözlenir (`ObservedOnly`), durum değiştirmez ve kırmızı hata ya da limit durumu üretmez.
- Codex'te arka plan alanı ve `StopFailure` yoktur; Codex alt ajan hook'ları ana oturum kimliğini kullanır. SubagentStart/Stop, SessionEnd ve Interrupt hook'ları KL-014G.3 ile her iki sağlayıcıda kuruludur; Codex tarafı Codex'in kendi hook güvenini bekler.
- Hook olayları sağlayıcı sıra numarası taşımaz. Sırasız bir `SessionEnd` oturumu kalıcı olarak kapatmaz (aynı oturum sürdürülebilir), ama açık kalmış alt ajanları kapatır ve "çalışıyor" durumunu "bilinmiyor"a çevirir. Biten ve durdurulan tur yerinde kalır. Açık bir soru ya da izin de "bilinmiyor"a döner, çünkü diyaloğu gösteren süreç kapanmıştır. Kayıp bir `SubagentStop` böyle düzelir. Bu etki `Subagents` onayına bağlıdır.
- **Durdurulan tur (KL-014G.4).** Doğrulanmış bir `Interrupt`, kendi turunun sorusunu ya da iznini kapatır ve oturumu `Stopped` yapar ("Durduruldu"). Bildirim, ses ve kutlama üretmez; önceki bildirimler geçmişte kalır. Başka bir turun `Interrupt`i açık soruya dokunmaz. Bir alt ajanın içinden gelen `Interrupt` ana oturumu durdurmaz. Çalışan alt ajanlar bitmiş sayılmaz, son bildirilen hâliyle listelenir. Durdurulan turun geç gelen `Stop`u bitiş, geç gelen sorusu da bekleyen soru sayılmaz. Durum migration 012 ile yeniden başlatmada korunur.
- **Sessiz oturum (KL-014G.4).** Çalışıyor görünen bir oturumdan 30 dakika hiç olay gelmezse kart "Bir süredir sinyal yok" der. Bu yalnızca gösterimdir: bitti sayılmaz, bildirim üretmez, saklanan durum değişmez ve ilk yeni olayda kart yeniden "çalışıyor" olur. Eşik gerçek kayıtlardan seçildi: 17.114 Claude aralığında turun içindeki en uzun sessizlik 24,5 dakikaydı, Codex'te 2 dakika. Bekleyen soru ve izinler bu kurala girmez, çünkü kullanıcı gerçekten uzun süre yanıtlamayabilir.
- Klauvie'nin hiç tanımadığı bir oturumun sırasız `SessionEnd` olayı hiçbir şey kaydetmez. Claude'un VS Code eklentisi pencere açılırken hiç kullanılmayan arka plan oturumları açıp kapatır; bunlar eskiden boş kart olarak birikiyordu.
- Yinelenen ve sırası bozuk olaylar, bağlantı kopması ve yeniden başlatma fixture'lı Rust testleriyle korunur. Canlı sağlayıcı testleri kullanıcı katılımı gerektirir ve DOĞRULANMADI olarak işaretlidir.

### Proje ve oturum kimliği

- Bir oturumun projesi **ilk** çalışma klasörüdür. Oturum sırasında cwd değişse de proje değişmez (DEC-025).
- Proje anahtarı Windows yoluna göre normalleştirilir: `/` → `\`, sondaki ayırıcı atılır, küçük harfe çevrilir. Aynı adlı iki farklı proje farklı anahtar alır ve kartlarda numaralanır. Türkçe karakterler korunur.
- Her oturum, projesi içinde kalıcı bir sıra numarası alır ("Claude · Oturum 3"). Kullanıcı oturuma ad verebilir (en çok 64 karakter, Rust'ta doğrulanır). İkisi de migration 008 `session_labels` tablosundadır; mevcut oturumlar migration sırasında numaralanır. Gösterilen adın önceliği: kullanıcının verdiği ad > sağlayıcının sohbet başlığı > "Oturum N" (KL-014G.3).
  - Claude başlığı, açık bir VS Code penceresindeki Klauvie Bridge eklentisinden (`claude agents --json` → `name`; yalnızca o anda açık sohbetler, klasörden türetilen geçici adlar atılır) ya da terminal oturumunda statusLine `session_name` alanından gelir. Codex başlığı App Server `thread/read` → `name` alanıdır.
  - Codex'in istem özeti (`preview`) okunur okunmaz atılır; saklanmaz ve Klauvie'ye gönderilmez. Başlık en çok 64 karaktere indirilir, denetim karakterleri ve gizli değere benzeyen kelimeler temizlenir.
  - Başlık bulunamazsa numaralı ad kalır; hiçbir ad uydurulmaz.

### Oturumlar ekranı ve geçmiş

- Açık oturumlar (bu süreçte doğrulanmış, bitmemiş) proje gruplarında gösterilir. Gruplar katlanabilir ve aciliyete göre sıralanır (bekleyen > incelemeye hazır > etkinlik > durduruldu > sinyal yok). Eski kategori sekmeleri kaldırıldı. Rust bölümleri (`DashboardSection`) değişmedi; gruplama yalnızca arayüzdedir.
- Son bilinen (`lastKnown`) oturumlar katlanmış bir **Son görülen** grubunda durur.
- **Geçmiş ekranı:** açık olmayan bütün oturumlar. Arama, proje grupları ve onaylı tek tek ya da toplu silme vardır.
- **Gizle ve unut ayrıdır.**
  - Kart menüsündeki "Oturumu temizle" (`hide_session`) yalnızca gizler ve hiçbir şey silmez. Oturumun bir sonraki olayı onu yeniden gösterir.
  - `forget_sessions` (`Session` ya da `History`) bitmiş oturumları kalıcı siler. Açık oturumlara dokunmaz.
- Yeni komutlar: `rename_session`, `hide_session`, `forget_sessions`, `retention`, `set_retention`. Yalnızca ana pencere yetkisindedirler.
- Kart menüsünden teknik ayrıntılar ve kimlik kopyalama kaldırıldı. Yeniden adlandırma ortak `Modal` kabuğunu kullanan bir diyalogdur.

### Bildirim merkezi eklemeleri

- **Otomatik okundu:**
  - Bildirimi aç: popup'tan açmak, o makbuzu okundu yapar.
  - Oturuma git: VS Code oturumu gösterdikten sonra yalnızca o bildirimi okundu yapar (popup ve merkez satırı).
  - Oturum çekmecesi: açıldığında, o oturumun okunmamış notlarını açılış başına bir kez okundu yapar. Kart, masa notu ve merkez satırı aynı yolu kullanır.
  - Bir işlem sürerken gelen yeni bildirim bu okumaya girmez.
  - Çekmecedeki notlarda bu yüzden Okundu düğmesi yoktur. Merkezdeki okundu/okunmadı eylemleri aynıdır.
- **Kopyala:** soru ve izin içeriği, çekmecede ve merkezin açılmış satırında düz metin olarak panoya kopyalanır. Metin görünenle aynıdır (`contentText`); hiçbir yere gönderilmez.
- **Masa:** en çok 3 not, oturum başına bir not, önce P1. Okunmuş bir P1, oturum hâlâ bekliyorsa masada kalır. Post-it ancak bekleme bitince masadan ayrılır.
- **Genişlik:** merkez çekmecesi sol kenarından yeniden boyutlandırılır. Bu, fareyle ve klavyeyle (ok tuşları) yapılır ve ayırıcının erişilebilir değerleri vardır. Genişlik 360–720 px arasında kalır ve `localStorage` `klauvie.centerWidth` anahtarıyla yeniden başlatmadan sonra da korunur.
- Zil ve bekleyen şerit aynı `unreadTotal` sayısını gösterir.

### Ayarlar ekranı

Kenar çubuğunda üç hedef vardır: Oturumlar, Geçmiş oturumlar ve altta Ayarlar. Ayarlar ayrı bir ekrandır; başlıktaki Geri düğmesi önceki ekrana döner. Solda altı bölümün listesi, sağda açık olan bölüm durur. Pencere 760 px'ten darsa liste üste geçer (KL-015D):

- **Genel:** dil ve azaltılmış hareket.
- **Vie ve kişiselleştirme:** takma ad, hareketlilik, 3D, imleç takibi, sürprizler ve **Animasyonları dene**. Bu düğme Oturumlar ekranına geçer ve masadaki Vie'nin yanında önizleme panelini açar.
- **Bildirimler:** seslendirme, ses düzeyi, Vie'nin hangi konularda konuşacağı, örnek ve **Plan limiti bildirimleri** (KL-014G.3). Kapatmak yalnızca duyuruyu susturur; değerler panoda kalır. Hangi olayların bildirildiği Entegrasyonlar'daki onaylarla belirlenir; bölüm oraya götürür.
- **Entegrasyonlar:** [yukarıda anlatılan](#paneltrust-üç-bağımsız-kavram) kartlar. Ayrı bir ekran değildir; ilk kurulum ve panodaki uyarılar bu bölümü açar.
- **Gizlilik ve veri:** neyin saklandığı, 7 ya da 30 günlük saklama süresi ve biten geçmişi silme. Süre `retention`/`set_retention` ile okunur ve yazılır; okuma `ReadRetention` ile salt okunurdur. 30'dan 7'ye inmek ve geçmişi silmek önce sorar ve geri alınamayacağını söyler.
- **Hakkında:** yonca, ad, slogan, sürüm ve sürüm kanalı, güncellemeler, proje sayfaları ve lisanslar.
  - Sürüm ve kanal `app_info` ile gelir. Yerel derleme kendini her zaman geliştirme sürümü olarak gösterir.
  - **Güncellemeler** (KL-018B): GitHub'a basılınca ve en çok günde bir kez kendiliğinden sorulur (`check_for_updates`). İndirme ve kurma ayrı ayrı kullanıcının onayını ister (`download_update`, `install_update`); ilerleme `update://changed` olayıyla gelir ve pencere yeniden yüklenirse `update_install` ile okunur. Yeni sürüm, Oturumlar ekranının üst şeridinde haber verilir. `localStorage` anahtarları: `klauvie.update.checkedAt` son başarılı kontrol, `klauvie.update.askedAt` son deneme, `klauvie.update.automatic` anahtarın durumu. Ayrıntı: [UPDATES.md](UPDATES.md).
  - Sürüm notları, GitHub deposu ve Sorun bildir, varsayılan tarayıcıda açılır (`open_project_page`). Arayüz yalnızca sayfanın adını gönderir; adresler Rust kodundadır.
  - Lisans metinleri programın içindedir (`app_info`, `third_party_notices`), özgün dilinde gösterilir ve uzun bildirimler yalnızca istenince okunur.

### Hareket

- Yan çekmeceler sağdan, merkez çekmecesi zilden aşağı 220 ms'de girer. Giriş mikro animasyonları en az 180 ms sürer, çıkışlar bilerek 100 ms'dir.
- Popup paneli sağdan kayar (32 px, 240 ms). Kayma `settled_shape` kutusunun içinde kalır, bu yüzden pencere bölgesi kırpılmaz. Bölge mantığı ve `unsafe` istisnası değişmedi.
- Azaltılmış harekette süreler 0,01 ms'ye iner ve çekmece animasyonu kapanır.
- Yan çekmece girerken sayfa 16 px genişliyordu (yatay kaydırma). `.drawer-layout` artık `overflow-x: clip` kullanıyor.

### Vie davranışı

- **İmleç kademeleri:** yalnızca pencere içindedir. İmleç konumu saklanmaz ve gönderilmez.
  - Gözler yaklaşık 200 ms'de döner.
  - 180 px yakında kök en çok 0,35 rad döner (400 ms).
  - İmleç Vie'nin yakınında 3 sn **sabit** kalırsa en çok 80 px meraklı bir yaklaşım yapılır (450 / 500 / 400 ms). Hareket sayacı sıfırlar. Yaklaşım yalnızca yeni kutu sahneye, pencereye ve engellere sığıyorsa olur.
  - Yaklaşımdan sonra 20 sn bekleme süresi vardır. Sabit duran imleç ikinci bir yaklaşım başlatmaz; önce yeni bir hareket gerekir.
  - Sakin modda yaklaşım ve otomatik egg yoktur; göz takibi, göz kırpma ve hafif nefes sürer.
  - Uykuda imleç izlenmez, yalnızca tıklama uyandırır.
- **Boşta saatleri:** göz kırpma 3–7 sn, çift kırpma 20–40 sn, nefes 8–15 sn, süzülme 15–30 sn, baş eğme 30–60 sn. Rastgele bakış kaldırıldı.
- **Egg aralığı:** dengeli modda 60–120 sn, oyuncu modda 30–60 sn, sakin modda hiç. E03 yalnızca önizlemede oynar.
- **Öncelik:** bildirim > bekleyen > uyanma > sürükleme > imleç > egg > boşta. İmleç Vie'nin yanındayken egg beklemeye alınır.

### Limitler ve oturuma git

- **Kullanım limitleri:** KL-014G.3 ile geldi. Panodaki "Plan limitleri" alanı her sağlayıcı için kalan yüzdeyi, sıfırlanmaya kalan süreyi ve okunma zamanını gösterir.
  - Kaynaklar: Claude için kullanıcının Entegrasyonlar ekranından açtığı hesap sorgusu (bütün sohbetler) (yalnızca kişisel derleme), Klauvie’nin Claude Code eklentisi (VS Code ve terminal, KL-018.1) ya da statusLine (yalnızca terminal oturumları), Codex için Klauvie'nin kendi açtığı kısa ömürlü, salt okunur App Server süreci.
  - `usage_limits` yalnızca saklanan son değeri okur; ekranın açılması sağlayıcıya istek göndermez. Pano revizyonu değişince yeniden okunur, ayrı bir yoklama yoktur.
  - Değer yoksa yüzde yerine nedeni yazar. Eski değer "son bilinen" olarak işaretlenir. Sıfırlanma zamanı geçince limit dolu ya da yenilenmiş sayılmaz, yeni okuma beklenir.
  - Birden fazla hesap "Hesap 1", "Hesap 2" diye ayrılır; e-posta saklanmaz ve gösterilmez.
  - %75, %90, %100 ve doğrulanmış yenilenme, hesap ve dönem başına birer kez duyurulur (ana pencere açıkken `notice://live` olayı, değilse popup). Aynı okumada birden çok eşik aşılırsa yalnızca en yükseği duyurulur. Ayarlardan kapatılabilir (`set_usage_notices`).
  - %100'de Vie A05'i oynar, süren bir oturum bildirimini kesmez. Sesler: "Limit sesleri (KL-016C)".
- **Oturuma git (KL-014G.3):** etkin. VS Code'da yerel **Klauvie Bridge** eklentisini (`apps/vscode-bridge`) gerektirir. Eklenti ilk kurulumdan eklenebilir ([ONBOARDING.md](ONBOARDING.md)).
  1. Klauvie, oturumun projesini açmış pencereleri eklentinin durum kayıtlarından bulur ve her birine sohbetin orada olup olmadığını sorar.
  2. Claude için eklenti, sohbetin açık olduğunu Claude Code'un belgelenmiş oturum listesiyle (`claude agents --json`), nerede çalıştığını süreç bilgisiyle doğrular. Kapalı bir Claude sohbetinin hâlâ var olduğunu model çağırmadan gösteren belgelenmiş bir yol yoktur; Klauvie bunu söyler ve sohbeti açmaz, çünkü Claude Code bilinmeyen bir kimliğe boş bir sohbetle yanıt verir. Codex için sohbetin varlığını Klauvie App Server'a sorar.
  3. Tek bir pencere kesinleşirse Klauvie onu öne getirir. Eklenti, pencere gerçekten odağı aldıktan sonra sağlayıcının kendi bağlantısını açar: `vscode://anthropic.claude-code/open?session=<kimlik>` ya da `vscode://openai.chatgpt/local/<kimlik>`. Açık bir Codex editör sekmesi varsa o öne gelir.
  - Doğru sohbet kesin değilse hiçbir şey açılmaz ve nedeni yazar: eklenti yok, proje açık değil, sohbet başka yerde çalışıyor, birden çok pencere uygun, sohbet açık değil, sohbet bulunamadı, pencere öne gelmedi.
  - VS Code, bir eklentinin bağlantısını ilk açışta kullanıcıya sorabilir ("Allow … extension to open this URI?"). Klauvie bu soruyu yanıtlamaz. Süre dolunca "VS Code sohbeti açmadı" der ve soruyu hatırlatır; bildirim okunmamış kalır. Soru yanıtlanana kadar o pencerede başka bir sohbet de açılmaz.
  - İstem parametresi hiç kullanılmaz; mesaj gönderilmez.
  - Claude bağlantısı [belgelidir](https://code.claude.com/docs/en/vs-code-settings.md). Codex bağlantısı için resmi bir belge sayfası bulunamadı; kurulu eklentinin (`openai.chatgpt-26.1215.61830`) incelenmesine dayanır ve bir güncellemeyle değişebilir.
  - Sınırlar: kapalı bir Claude sohbetine gidilmez. Panelde başlayıp sonra terminalde sürdürülen bir Codex sohbeti hâlâ editörde sayılır.
- **Bağlı onayı güncelleme:** sözleşme yeni bir olaya izin verdiğinde bağlı yapılandırmanın kartı izlenmeyen olayları adıyla yazar. "Onayı güncelle…" düğmesi, Klauvie açıldıktan sonra o panelde bir yanıt bitip bağlantı yeniden kontrol edilince çıkar. Yeni olay formda hiçbir zaman önceden işaretli gelmez.

### Ölçümler (gerçek uygulama, 2026-12-17, 144 Hz ekran, 16 çekirdek)

| Ölçüm | Sonuç |
| --- | --- |
| Vie çizimi, REST'te | 0 kare/sn |
| Vie çizimi, boşta jestlerde | en çok 30 kare/sn (30 sn ortalaması yaklaşık 11) |
| Vie çizimi, imleç hareketinde | 29 kare/sn |
| Gizli pencere | 0 kare, `visibilitychange` 'hidden', CPU %0,01–0,02 |
| Görünür CPU, Oturumlar | %0,29 |
| Görünür CPU, Entegrasyonlar | %0,01 |
| Bellek, gizli pencere (özel MB) | uygulama 7,6; GPU 128,9; renderer 76,3; tarayıcı 35,8 |
| Vie 3D'nin JS yığını maliyeti | +2,5 MB |
| Vie 3D'nin GPU maliyeti | GPU sürecinin gürültüsü içinde (yaklaşık 40 MB salınım) |

- Önceki "148 kare/sn" ölçümü, 144 Hz ekrandaki rAF çağrılarıydı; çizilen kare değildi.
- Ölçüm tuzağı: Playwright `connectOverCDP` gizli bir sayfayı yeniden 'visible' gösterir. Gizli ölçümler bu yüzden CDP bağlanmadan yapıldı.
- Düşük donanım, çoklu monitör ve uzun süreli testler yapılmadı.

**KL-014G.3 (23 Aralık 2026, normal release exe, 950×1000, Oyuncu modu, 16 çekirdek)**

| Ölçüm | Sonuç |
| --- | --- |
| Vie çizimi, imleç hareketinde | 31 kare/sn |
| Vie çizimi, Oyuncu modunda boşta (60 sn ortalaması, jestler dahil) | 18 kare/sn |
| Görünür CPU, 3D açık / kapalı | %0,26 / %0,07 |
| CPU, küçültülmüş / tray | %0,02 / %0,00 |
| Özel bellek, 3D kapalı → açık | GPU 145,5 → 168,2 MB; renderer 59,0 → 65,2 MB (toplam yaklaşık +29 MB) |

- GPU sürecinin belleği aynı durumda bile 113–208 MB arasında oynadı; 3D farkı bu yüzden yaklaşıktır.
- Ölçüm tuzağı: pencere küçültülünce .NET `MainWindowHandle` Klauvie'nin yardımcı bir penceresini verir. Ana pencere sınıf ve başlıkla (`Tauri Window`, `Klauvie`) bulunmalıdır.

**KL-015E (24 Aralık 2026, normal release exe, yalıtılmış veri, RTX 5070)**

| Ölçüm | Sonuç |
| --- | --- |
| İlk ekran | 0,64 sn (derlemeden sonraki ilk açılış 1,25 sn) |
| Popup'ta ilk içerik, izin | 1375–1458 ms → 473–562 ms |
| Popup'ta ilk içerik, soru | 1614–1649 ms → 823–859 ms |
| CPU (bir çekirdeğin yüzdesi): 3D boşta / animasyonda / tray / 3D kapalı | %1,72 / %10,15 / %0,26 / %0,39 |
| Toplam bellek: 3D açık / 3D kapalı | 272 / 220 MB |
| 15 popup açılıp kapanması | 308 → 348 → 345 MB; ilk turdan sonra artış yok |
| 180 kez kesilen animasyon, 4 tur, turlardan 22 sn sonra | 339, 361, 359, 374 MB (başlangıç 258 MB) |

- Son satırda bellek başlangıç değerine dönmedi; 4 turda sınırsız bir artış görülmedi, saatler süren bir test yapılmadı.

**KL-016E (25 Aralık 2026, Vie'nin sesiyle, normal release exe, yalıtılmış veri, RTX 5070)**

| Ölçüm | Önce (KL-016 öncesi exe) | Sonra |
| --- | --- | --- |
| İlk ekran | 0,49–0,73 sn (derlemeden sonraki ilk açılış 1,35 sn) | 0,69–0,76 sn (ilk açılış 1,01 sn) |
| CPU (bir çekirdeğin yüzdesi): ana pencere boşta / tray | %0,00–2,93 / %0,52–1,04 | %0,20–4,10 / %0,52–1,04 |
| Toplam bellek: ana pencere / tray / tray'de üç cümleden sonra | 267–280 / 277–293 / 365–386 MB | 307–310 / 277–285 / 355–363 MB |
| Olaydan sese, ana pencere: soru / izin / inceleme | 2,38 / 0,74 / 0,47 sn | 2,45 / 0,86 / 0,50 sn |
| Olaydan sese, popup: soru / izin / inceleme | 3,44 / 1,82 / 1,68 sn | 3,43 / 1,87 / 1,71 sn |
| Popup penceresi, olaydan sonra | 103–146 ms | 119–135 ms |

- Boştaki CPU'nun üst değerleri, ölçüm penceresine Vie'nin kendi hareketi denk geldiğinde görülür; hemen ardından alınan ölçüm %0,20 idi.
- Sorunun sesi bilerek geç başlar: cümle, animasyonun ses anını bekler.
- Üretim paketi tarayıcıda 100 cümleyi art arda çaldı: hata yok, aynı anda en çok bir ses var, `AudioContext` açılmadı, olay dinleyicisi ve DOM düğümü sayısı değişmedi, JS belleği 5,98 → 6,26 MB oldu.
- Kayıp veya bozuk ses dosyası ve WebGL bağlamı kaybı KL-016.1'de exe'de de denendi (aşağıda).

**KL-016.1 (25 Aralık 2026, uzun süreli kararlılık, normal release exe, Vie'nin sesiyle, yalıtılmış veri, RTX 5070)**

Uzun test 195,6 dakika sürdü: 1320 sentetik olay, 195 popup, 569 cümle, hatasız. Bellek, süreçlerin özel belleğinin (private bytes) toplamıdır; paylaşılan bellek iki kez sayılmaz.

| Ölçüm | Sonuç |
| --- | --- |
| Toplam bellek, turların dinlenme ortancası | 1. tur 254 MB, 2. tur 423 MB, 20. tur 450 MB, 40. tur 456 MB |
| Aynı ortancanın artışı, ilk 15 dakikadan sonra | saatte 7,8 MB; büyük bölümü sayfa ve GPU süreçlerinde |
| JS belleği, çöp toplamadan sonra (tanı) | 1. tur 7,6 MB, 40. tur 9,0 MB |
| DOM düğümü / olay dinleyicisi, çöp toplamadan sonra | 1. turdan sona kadar 621–628 / 214–219 |
| Canlı WebGL bağlamı / `AudioContext` | 1 / 0 (yanında en çok bir tane bırakılmış, toplanmayı bekleyen bağlam) |
| 500 olaydan 5 dk sonra: 3D ve ses / 3D / ses / ikisi de kapalı | 350 / 269 / 348 / 302 MB |
| Popup, olaydan sonra (5 turun ortancası): pencere / metin / panel tam görünür | soru 40 / 767 / 769 ms, izin 40 / 157 / 880 ms, inceleme 40 / 151 / 862 ms |

- Kesintisiz dinlenme, hata ayıklama bağlantısı olmadan, 75 dk: ilk 15 dakikadan sonra bellek 377–386 MB arasında kaldı, `klauvie-desktop.exe` 12,6 MB'ta sabitti. Ana pencere boştayken CPU ortalaması bir çekirdeğin %4,3'ü, tray'de %0,0–0,3.
- Uzun testin sonundaki 10 dakikalık dinlenmede bellek ~460'tan ~520 MB'a basamak yaptı. Benzer ~40 MB'lık GPU süreci basamağı 3D ve ses kapalıyken de görüldü; nedeni kanıtlanmadı, 75 dakikalık ölçümde tekrarlanmadı.
- Açılıştaki ~250 MB'tan ~420 MB'a çıkışın büyük bölümü WebView2'nin GPU sürecindedir; ~30 MB'ı ilk cümlede bir kez açılan ses hattıdır. 3D ve ses kapalıyken artış küçülür ama kaybolmaz. Uygulamanın kendi nesnelerinde (JS, DOM, dinleyici, WebGL, tanıtıcı) süren bir artış bulunmadı; bu yüzden bellek için kod değiştirilmedi, zorla çöp toplama ya da WebView yenileme eklenmedi.
- Exe'de, hata ayıklama bağlantısından istek kesilerek denendi: kayıp ve bozuk ses dosyası yalnızca kendi cümlesini atlatır, sıradaki 0,7 sn sonra çalar. WebGL bağlamı kaybolunca ana pencere de popup da sabit resme geçer, ses sürer.

**KL-014G.4 (23 Aralık 2026, normal release exe, 950×1000, Oyuncu modu, 240 Hz ekran)**

| Ölçüm (50 sn) | Önce | Sonra |
| --- | --- | --- |
| Uyanıkken çizim ortalaması | 17,2 kare/sn | 19,0 kare/sn (bu pencereye iki sürpriz animasyon denk geldi) |
| Animasyonlar arasında çizim ve rAF | 0 ve 0 | 0 ve 0 (en uzun duruş 3,4 sn) |
| rAF çağrısı, çizilen kare başına | 7,8 | 4,1 |
| Sürekli animasyonda rAF | 240/sn | 125/sn |
| Sürekli animasyonda CPU (bir çekirdeğin yüzdesi) | GPU süreci 5,5; renderer 5,1 | GPU süreci 4,6; renderer 4,3 |
| Küçültülmüş pencere, 12 sn | 0 kare | 0 kare, 0 rAF |

- Boştaki 18,4 kare/sn ortalaması sürekli çizim değildi. Oyuncu modunda göz kırpma, nefes, eğilme ve süzülme jestleri zamanın yaklaşık üçte ikisini 30 kare/sn ile doldurur; aralarda hiçbir şey çizilmez. Ortalama, pencereye düşen jest ve sürprizlere göre değişir.
- Gereksiz olan iki şey giderildi. Döngü çizimler arasında her ekran karesinde uyanıyordu, artık zamanlayıcıyla uyuyup tek rAF ister. Zaten duruş pozunda biten jestlerden sonra aynı poza yapılan 0,25 sn'lik geçiş (yaklaşık 8 kare) kaldırıldı.
- Jest sıklığı bir tasarım kararıdır ve değiştirilmedi. Dengeli mod daha az çizer.

**Popup, gerçek uygulamada (KL-014G.4, test oturumlarına gönderilen sentetik olaylarla)**

| Davranış | Ölçüm |
| --- | --- |
| Kendiliğinden kapanma | P2 7,9 sn; P1, P2'nin yerini aldıktan 10,0 sn sonra |
| Hover | 8 sn üzerinde tutulan P1 kapanmadı; imleç ayrılınca kalan 5,6 sn'yi kullandı |
| Kapat düğmesi | Tıklamadan sonra solma, 0,8 sn'de pencere yok oldu; bildirim okunmamış kaldı |
| Öncelik | Bekleyen P1, P2'yi en az süresi dolunca kapattı ve yerine geçti |
| Yerleşim | İmlecin monitöründe, sağ alttan 16 px içeride (iki monitörde ölçüldü) |
| Tıklama geçirgenliği | Vie yerleşince boş alana yapılan tıklama alttaki pencereye gider; panel ve Vie'nin köşesi tıklamayı almaya devam eder. Vie panele tutunup çekerken pencere tüm alanını korur |
| Odak | Popup odağı almadı |

### Yayın engelleri

- Vie'nin ses kayıtları Git'te yoktur. Yayımlanacak pakete yalnızca `npm run installer -- <kanal> --voices <klasör>` ile, listedeki 32 dosya olarak girer; `check:dist` başka her derlemede kayıt bulursa başarısız olur ([AUDIO.md](../assets/vie/audio/AUDIO.md)).
- Codex alt ajanları sahip kararıyla ertelendi (23 Aralık 2026). Kalan canlı doğrulamalar [BACKLOG.md §2](BACKLOG.md) içindedir.
- Klauvie Bridge artık Claude Agent SDK içermez (KL-017C). Diğer engeller [BACKLOG.md §6](BACKLOG.md) içindedir.
- Kurulum paketi hazırdır ama yayımlanmadı ve Windows kod imzası yoktur (KL-018A, [INSTALLATION.md](INSTALLATION.md)).
- KL-014G'nin kabulü (23 Aralık 2026) dağıtım onayı değildir.


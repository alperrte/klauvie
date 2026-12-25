# KL-005 · SQLite deposu ve olay hattı

`klauvie-storage` domain oturumlarını, normalize edilmiş olayları ve core bildirim türlerini yerel SQLite dosyasına yazar. Windows’ta `Storage::open_default()` veri dizini olarak `%LOCALAPPDATA%\Klauvie\data` ve dosya olarak `klauvie.db` kullanır. Testler `Storage::open` ile ayrı geçici dizinler açar.

## Dosya izinleri ve migration

Windows’ta yeni dizine yalnızca işlem sahibinin SID’sini içeren, alt dosyalara miras kalan korumalı DACL uygulanır. Açılışta dizin, veritabanı ve mevcut WAL, SHM ve journal dosyaları denetlenir. Unix’te aynı kullanıcıya ait dizinlerde `0700`, dosyalarda `0600` aranır. Uygunluğu doğrulanamayan bir dosya kullanıma açılmaz. Yeni oluşturulan klasör bu kurala uymazsa (yönetici olarak başlatma) hemen geri silinir. Yerel dosya sistemi gerekir. Aynı Windows hesabındaki süreçler ve yönetici yetkisi bu sınırın dışındadır. Dosyalar ve yedekler uygulama düzeyinde şifrelenmez. [Windows dosya güvenliği](https://learn.microsoft.com/windows/win32/fileio/file-security-and-access-rights)

Bağlantı WAL, `synchronous=FULL`, etkin foreign key, 500 ms busy timeout ve bellek içi geçici SQLite deposu kullanır. V1 kurulumunda ilk tablo oluşmadan incremental auto-vacuum etkinleştirilir. `application_id`, `user_version`, migration tablosu ve sürüme ait şema tanımı açılışta denetlenir. Mevcut bir DB önce salt okunur değerlendirilir ve daha yeni sürüm reddedilir. Şema komutları bir transaction içinde uygulanır. Mevcut sürüm yükseltilirken yazıcı kilidi tutulur ve ikinci bağlantı SQLite Backup API’siyle commit edilmiş sayfaları aynı özel dizindeki `pre-migration-*.db` dosyasına kopyalar. Hata halinde migration geri alınır ve varsa yedek korunur. [SQLite PRAGMA](https://www.sqlite.org/pragma.html) · [SQLite Backup API](https://sqlite.org/c3ref/backup_finish.html)

## Rust sözleşmesi

- `Storage::transaction` bir olay, son oturum özeti ve bildirimi atomik olarak yazabilir. İlk adım `insert_event` olabilir. Depo `Duplicate` döndürürse çağıran özet ve bildirim güncellemesini atlayabilir. Oturum foreign key’i commit sırasında doğrulanır.
- Oturum kimliği sağlayıcı ve gerçek session ID çiftidir. Configuration ve workspace bilgilerinin ayrı sütunları vardır. `LastKnownSession` diskten yüklenen özeti ifade eder. Oturumun şu an etkin olup olmadığını çalışma zamanı yeniden doğrular.
- SQLite olaylara kalıcı `receipt_order` atar. Sıra commit edilen olaylar için yeniden açılışta devam eder ve silinmiş değerler yeniden kullanılmaz. UTC zamanları Unix epoch’tan itibaren işaretli mikrosaniye olarak saklanır. Güvenilir sağlayıcı kimliği oturum kapsamında tekrar ayıklanır. Kimliksiz olaylar ayrı kalır. Aktivite kategorisi saklanır ve araç adı kalıcı veriye girmez.
- Bildirim geçmişi ve dismissal yapılmamış aktif bildirimler ayrı sorgulanabilir. `read_at` ve `dismissed_at` birbirinden bağımsızdır. KL-005A/B’nin artan receipt tabanlı repository çağrıları dahili kullanım için kullanılabilir. Ayarlarda 7 ve 30 gün seçenekleri bulunur. Başlangıç değeri 7 gündür.

## KL-005B · Transactional Event Pipeline

`PersistentEventReceiver` kimliği doğrulanan hook gövdesini mevcut `PanelTrust` kurallarıyla değerlendirir. `EventCoordinator` SQLite bağlantısını tek yazıcı iş parçacığında tutar. Yazıcı SQLite’ın verdiği receipt ile mevcut core state machine’den bir oturum geçişi hesaplar. Olayı, özeti, güvenilir sıra eşiğini ve varsa bildirimi aynı transaction’da yazar. Başarılı commit sonrası Registry önbelleği ve canlı bildirim kuyruğu güncellenir. Commit hatasında Registry ve bildirim kuyruğu ilerlemez. `PipelineStatus` storage hatasını ve kayıp RAM batch sayısını bildirir.

- V2, son güvenilir sağlayıcı sırasını oturum başına saklar. V1 yükseltmesinde mevcut olaylardaki en büyük güvenilir sıra değerinden doldurulur. Önceki olay satırı silinse bile oturum durduğu sürece eşik korunur. Registry, bir oturumun sonraki olayı geldiğinde özeti ve eşiği SQLite’tan alır. Yerel receipt sırası, sağlayıcı sırasından bağımsızdır.
- Kuyrukta en çok 128 iş bulunur. Bunların en çok 96’sı normal iş olabilir. P1 ve P2 farklı oturumların P3 kayıtlarının önüne geçebilir. Aynı oturumdaki önceki P3 kayıtları önemli olayla tek transaction’da işlenir. Normal batch en çok 16 kaydı ve yaklaşık bir saniyelik beklemeyi hedefler. Sekiz önemli işten sonra süresi dolmuş normal batch’e, sekiz P1’den sonra uygun P2’ye sıra verilir. Geçerli transaction bitmeden öncelik değişmez.
- SQLite kilit beklemesi yazıcıda 100 ms ile sınırlıdır. IPC sınırı 500 ms’dir. Yavaş disk I/O’su bu süreden uzun sürerse pipe beklemeyi kesebilir. Yazıcıdaki işlem kendi sonucuna kadar devam eder. Başarılı commit sonrasında ACK kopsa bile dayanıklı kayıt SQLite’ta kalır.
- Canlı bildirim kuyruğu 128 öğe tutar. Doluysa taşma sayacı artar ve bildirim SQLite üzerinden okunabilir. B aşamasında panel doğrulama aracı için KL-004 RAM alıcısı da kullanılabilir. Kalıcı çalışma için `PersistentEventReceiver` seçilir. [IPC sonuçları](IPC.md)

## KL-005C · Geçmiş ve veri yaşam döngüsü

`event_history` en büyük receipt önce, `session_history` en son görülme zamanı ve eşitlikte en büyük satır kimliği önce döner. `notification_history` P1’i P2’den önce, her grubu azalan receipt sırasıyla döndürür. Üçü de varsayılan 50, en çok 200 kayıtlık tipli cursor kullanır. İlk sayfa en büyük görülebilir kimliği üst sınır olarak kaydeder. Bir sonraki çağrıda aynı filtre ve cursor kullanılır. Bu sınır yeni eklenen satırları dışarıda bırakır. Arada silinen veya filtreyi artık karşılamayan kayıtlar sayfadan çıkar. Son görülme zamanı değişen bir oturum yenilemede daha yukarıda görünebilir. Filtreler uzun süreli bir SQLite snapshot’ı tutmaz.

Workspace filtresi oturumun **güncel** workspace alanını kullanır. Olay anındaki workspace için tarihsel bir iddia oluşturmaz. Oturuma bağlanmamış olaylar workspace filtresine girmez. Olaylar yerel alınma, bildirimler oluşturulma ve oturumlar son görülme zamanı üzerinden tarih aralığına girer. Alt sınır dahil, üst sınır hariçtir.

Retention yerel UTC receipt zamanına göre 7 veya 30 günü dolduran olayları en fazla 64 satırlık transaction’larla temizler. Kapatılmamış P1/P2, okunmuş olsa bile korunur. Bildirimin bağlı olduğu olay ve oturum kalır. Örneğin aynı oturumdaki 9 günlük normal aktivite ile 9 günlük kapatılmış P2 silinebilir, 9 günlük okunmuş ama açık P1 ve bağlantıları saklanır. Olayı ve bildirimi kalmayan süresi dolmuş oturum silinebilir. Receipt değerleri yeniden kullanılmaz.

`EventCoordinator::start_with_lifecycle` başlangıçta ve sonraki yaklaşık 24 saatlik aralıklarda retention, rutin yedek, pasif WAL checkpoint ve 64 sayfaya kadar incremental vacuum çalıştırır. Aynı yazıcı her adım arasında hazır olaylara öncelik verir. `request_maintenance` tek bekleyen bakım isteği alır ve tipli sonuç döndürür. Bakıma başlanmış bir dosya I/O çağrısı tamamlanana kadar sürebilir. Uzun süreli yoğunluk bakımı erteleyebilir. Zaman sınırları çalışan uygulamada bakım sırasında ve yeniden açılışta uygulanır.

### Yedekler ve kullanıcı temizliği

- Rutin yedekler aynı özel dizinde yaklaşık 24 saat arayla, en çok 3 dosya ve 72 saatlik yaş sınırıyla tutulur. SQLite Backup API, commit edilmiş WAL verisini 32 sayfalık adımlarla kopyalar. Hazır olay varsa geçici kopya temizlenir ve bakım sonraki boşluğa ertelenir. Tamamlanan dosya senkronize edildikten sonra yayımlanır. Kapasite rotasyonu başarılı yayımdan sonra eski kopyayı kaldırır. Yayımlama başarısızsa süresi dolmamış sağlam yedekler korunur.
- Retention kayıt sildiğinde, 30 günden 7 güne geçildiğinde veya kullanıcı aktiviteyi temizlediğinde, bir oturumu ya da bildirimi sildiğinde rutin yedekler SQLite değişikliği commit edilmeden önce kaldırılır. Veritabanı işlemi sonradan geri alınırsa silinen yedekler geri getirilmez. Yedek oluşturma ancak süresi dolmuş, silinebilir satırlar temizlendikten sonra devam eder.
- `Clear Activity History`, başlangıç receipt sınırına kadar bildirimsiz olayları parça parça siler. Aktif ve kapatılmış bildirimlerin olayları, oturum özetleri ve saklanan ayarlar korunur. Yeni olaylar sonraki temizliğe kalır. Eski rutin yedekten temizlenen aktiviteye uygulama üzerinden geri dönülemez.
- `Delete All Local Data` açık onay, kapalı runtime ve kapatılmış harici SQLite araçları gerektirir. Harici silme, SQLite erişim kilidini ve örnek kilidini kontrol eder. Başlatma veya kapanış sürüyorsa `Busy` döner. Runtime içinden onaylı silme, çalışan bileşenler kapandıktan sonra örnek kilidi elde tutularak yapılır. İşlem aktif bir SQLite aracının WAL kilidini de denetler. Yalnızca bu depoya ait DB ve yardımcı dosyalar, rutin yedekler ve migration yedekleri silinir. Kilit dosyaları koordinasyon için boş olarak kalır. Bir dosya sistemi hatasında işlem yeniden çağrılabilir.
- Migration kurtarma yedekleri rutin rotasyona girmez. Eski biçim sonraki kullanıcı silmelerini kanıtlayamadığı için uygulama tüm `pre-migration-*.db` kopyalarını mantıksal karantinada tutar. Kurtarma onayı `UnprovenRecovery` döndürür. Ana veritabanı yoksa veya boşsa ve böyle bir kopya varsa açılış aynı teşhisle durur. Retention ve Clear Activity bu kopyaları açmadan ve değiştirmeden çalışır. Onaylı Delete All bunları da siler. Gelecekteki restore biçimi, hangi silmelerin uygulandığını bağımsız olarak doğrulamadan herhangi bir kopyayı kullanıcıya açamaz. Bu sınır Klauvie içindeki işlemleri kapsar ve adli silme garantisi vermez. [SQLite Backup API](https://sqlite.org/c3ref/backup_finish.html) · [SQLite bakım PRAGMA’ları](https://sqlite.org/pragma.html)

## KL-005D · Runtime ve kurtarma

`RuntimeHost::launch_default` Windows’ta sabit özel veri dizininde özel örnek kilidini SQLite açılmadan önce alır. Aynı dizine ikinci açılış `FocusExistingInstance` döndürür. Host dizin izinlerini ve şemayı doğrular, migration’ları tamamlar, son oturum ve bekleyen bildirim özetlerini hazırlar, tek yazıcıyı ve otomatik bakımı başlatır. Ardından yetkili Windows IPC alıcısını bağlar. `MonitoringReady` hem SQLite hem IPC hazırken görünür. `launch_portable` geçici veya özel bir dizinde depolama akışını çalıştırır ve IPC’nin kullanılamadığını bildirir.

Yeniden açılışta özet ve watermark doğrudan SQLite’tan okunur. Oturumlar `LastKnown` görünür, en son kaydedilen agent state ve lifecycle değerlerini taşır. `LiveVerified` için bu çalıştırmada ilgili oturumdan onaylı kurala uyan, taze ve commit edilmiş olay gerekir. Bu işaret bir süreç liveness garantisi vermez. Doğrulanmış oturumlar durum önbelleğinden (256) ayrı, en çok 4.096 anahtarlık bir sette tutulur. Durum önbelleğinden çıkan bir oturum doğrulanmış kalır. Set dolarsa en uzun süre önce doğrulanan anahtar unutulur ve o oturum yeni bir uygun olaya kadar tekrar `LastKnown` görünür. Sağlayıcı ve session ID oturum anahtarıdır, workspace ve configuration ayrı metaveridir.

`snapshot` SQLite oturum ve bildirim sayfalarını tek yazıcı üzerinden ve aynı SQLite okuma transaction’ında alır. Başka bir SQLite bağlantısı arada commit etse de aynı yanıtın iki sayfası farklı commit’leri görmez. Varsayılan bildirim sayfası kapatılmamış P1/P2’yi içerir ve okunma zamanları korunur. Tarihsel sorgu ayrıca kapatılmış kayıtları ve zamanlarını döndürebilir. Başlangıçtaki bekleyen kayıtlar için host başına en fazla bir sessiz özet alınabilir. Yalnızca ayrı canlı kuyruktaki commit edilmiş yeni bildirimler ses veya animasyon için adaydır. UI canlı kuyruğu yetiştiremezse SQLite geçmişi üzerinden uzlaşabilir.

UI önce `subscribe` ile revision kanalına bağlanır, sonra snapshot alır. Kanal değeri snapshot revision’ından yeniyse ilk sayfayı yeniden sorgular. Kanal aynı anda art arda commit’leri tek güncellemede birleştirebilir. Watch referansları bir `await` boyunca tutulmaz. Sıra host ömründe artar ve manuel Retry boyunca korunur. Her yeni süreçte abonelik ve ilk snapshot yeniden kurulur. SQLite’ın işaretli mikro-saniye formatı korunur. UI özetlerindeki bütün zaman alanları `UnixMillis` ile işaretli UTC Unix milisaniye olarak döner.

Geçici SQLite kilidi `Busy` olarak görünür ve sonraki başarılı yazıda sağlık düzelir. Geçmişteki hatalar ayrıca teşhis için saklanır. Kritik arıza yeni kalıcı ACK’leri durdurur. Manuel `retry` mevcut kaynakların kapanmasını bekler, aynı dizini açar, onaysız reset, restore veya silme yapmaz. Bakım hatası ayrı teşhis alanında görünür. `ClearActivity` aynı yazıcının bakım API’sini kullanır.

Dashboard gizleme hostu çalışır bırakır. Exit önce IPC’yi durdurur, yeni iletileri ve bakımı kapatır ve kabul edilmiş işleri ele alır. Yaklaşık iki saniye dolduğunda henüz başlamamış P3 kayıtlarından vazgeçilir. Başlamış SQL işlemi kendi sonucuna ulaşır. Yazıcı veya IPC henüz kapanmadıysa host `Draining` döndürür. Çağıran sonucu tekrar sorgulayabilir. Rapor bekleyen, kalıcı olarak doğrulanan ve başarısız işleri ayrı sayar. Yazıcı paniğinde henüz kuyruktaki işler başarısız sayılır. Yazıcının almış olduğu ve sonucu yayınlanmamış işler doğrulanmamış sayılır, çünkü SQLite commit etmiş olabilir. Kaynaklar kapanana kadar iş parçacıkları örnek kilidini tutar. Onaylı Delete All için hostun ve harici SQLite araçlarının bağlantıları kapanmış olmalıdır. Pencere odaklama ve tray uygulaması UI aşamasına aittir.

## KL-005E · Hata ve kurtarma sınırları

Migration kopyası aynı özel dizinde geçici `pre-migration-*.tmp` adıyla hazırlanır. Tamamlanan tek dosya senkronize edilir ve var olan bir yedeğin üzerine yazmadan `.db` olarak yayımlanır. Ana DB boş veya kayıpsa yönetilen bir günlük, rutin yedek ya da migration kopyası bulunması otomatik yeni DB oluşturmayı engeller. Yalnızca açıkça onaylanmış Delete All geçici migration kopyalarını da kapsar.

Clear Activity geçmişi ana veritabanından ve eski rutin yedeklerden kaldırır. Eski metadata karantinadaki migration kopyalarında veya kesilmiş bir migration’ın geçici kopyasında fiziksel olarak kalabilir. Bu dosyalar yerel kullanıcı alanındadır ve Klauvie’den geri yüklenemez. Aynı kullanıcı, yönetici ve adli dosya kurtarma bu uygulama sınırının dışındadır.

| Hata | Kalıcılık, ACK ve toparlanma |
| --- | --- |
| Yükseltmede `SQLITE_FULL` veya salt okunur bağlantı | Migration rollback yapar. Önceki şema, ayarlar ve commit edilmiş WAL verisini içeren kurtarma kopyası korunur. |
| Commit öncesi ayrı sürecin beklenmedik çıkışı | Dört ilişkili kayıt da SQLite tarafından geri alınır. Registry ve ACK aşamasına ulaşılmaz. |
| Commit sonrası süreç çıkışı veya kaybolan ACK | Dört kayıt da yeniden açılışta okunur. Teslim istemcide belirsiz olabilir. Güvenilir ID ile tekrar gelen kayıt ikinci bildirim üretmez. |
| Runtime `SQLITE_BUSY` | Yazıcı kalıcı onay vermez. Bir sonraki başarılı yazı geçici sağlık durumunu temizler. |
| Pipeline sınırında enjekte edilen `SQLITE_IOERR_WRITE` veya `SQLITE_FULL` | `Busy` ACK, değişmeyen Registry, revision ve bildirim kuyruğu, manuel Retry gerektiren sağlık durumu. Bu test fiziksel disk arızası üretmez. |
| Başlamamış P3, kapanış süresi dolmuş | Kayıp sayılır. İşleme alınmış ve sonucu belirsiz işler ayrıca raporlanır. |

## Migration 004 · PanelTrust

V4, `panel_trust` tablosunu ekler. Satır anahtarı `(provider, configuration_id)` çiftidir. Satırda kapsam, beyan edilen yüzey, yetenek bit maskesi, onay anındaki sözleşme sürümü, onay zamanı (UTC mikrosaniye) ve yapılandırma dizini tutulur. Yapılandırma kimliği 64 karakterlik küçük harf onaltılık değerdir. Kodlar ve sınırlar `CHECK` kısıtlarıyla korunur. Tablo `STRICT` ve `WITHOUT ROWID` tanımlıdır. Konuşma, kaynak veya hook içeriği saklanmaz. [Güven modeli](DESKTOP.md#paneltrust-üç-bağımsız-kavram)

V5, `session_attention_turns` tablosunu ekler. Satır anahtarı `(provider, provider_session_id)` çiftidir ve oturum silinince `ON DELETE CASCADE` ile silinir. `turn` yalnızca dikkat sürerken tutulan opak tur kimliğidir (1–512 bayt). Dikkat kapanınca satır silinir; migration 012 ve 014'ten beri durdurulan ve biten turun kimliği de burada durur. Mevcut satırlar için tur bilgisi üretilmez. Tablo `STRICT` tanımlıdır.

- Okuma en çok `MAX_PANEL_TRUST = 64` kayıt kabul eder. Daha fazlası `InvalidSchema` olarak raporlanır ve runtime güven listesini boş başlatır.
- Bilinmeyen yetenek biti, kapsam veya yüzey kodu okumayı bozmaz. Runtime bu satırı `Unreadable` gösterir ve uygulamaz. Kayıttaki sözleşme sürümü bilgi amaçlıdır. Etkin yetenekler her açılışta güncel sözleşmeyle kesiştirilir.
- Retention ve Clear Activity güven kayıtlarına dokunmaz. Onaylı Delete All, veritabanıyla birlikte bunları da siler.
- V3→V4 yükseltmesi diğer sürümlerle aynı yedek ve geri alma akışını kullanır. Regresyon testleri boş tabloyu, V3 şemasını taşıyan migration kopyasını ve hatalı şema komutunda geri almayı kontrol eder.

Migration, ACL, IPC ve süreç kesintisi regresyonları geçici sentetik veriler kullanır. V1→V2→V3 fixture’ı, WAL’da commit edilmiş ayar ve okumaları, iki sağlayıcının eşleşen oturum kimliklerini, yabancı anahtarları ve yeniden açılışta tek migration geçmişini kontrol eder.

## Migration 006 · Bildirim içeriği (KL-010)

V6 üç `STRICT` tablo ekler: `notification_content` (biçim, kısaltıldı bayrağı ve izin özeti), `notification_questions` ve `notification_question_options`. Her satır bildirimin `receipt_order` değerine bağlıdır ve `ON DELETE CASCADE` ile bildirimle birlikte silinir. Böylece 7/30 gün retention, Clear Activity ve Delete All içeriği de kapsar. Var olan bildirimlere içerik üretilmez, onlar genel metinle gösterilir.

- Biçim kodları: 1 soru, 2 izin. İşlem kodları: 1 komut, 2 dosya düzenleme, 3 dosya okuma, 4 arama, 5 diğer.
- Bayt sınırları `CHECK` ile korunur: başlık 48, soru 400, seçenek etiketi 120, seçenek açıklaması 240, araç 64, hedef 160, program 32, açıklama 200. Soru ve seçenek sayısı en çok 4'tür. Bir bildirimin içeriği toplam 8 KiB'ı aşamaz.
- İçerik yalnızca bildirim türü içerikle eşleşiyorsa yazılır (soru içeriği soru bildirimine, izin özeti izin bildirimine). Okumada metinler sınırlarına göre yeniden denetlenir. Kuralı bozan bir satır, diğer şema bozulmalarında olduğu gibi `InvalidSchema` olarak raporlanır.
- Ham hook payload'ı, komut satırı, dosya içeriği ve ortam değişkenleri saklanmaz.

## Bildirim merkezi sorguları (KL-011)

Yeni tablo veya migration yoktur. Okuma `notifications` tablosundan, durum bölümlemesiyle yapılır: kapatılmış > okunmuş > okunmamış. Bir bildirim tek bir durumdadır; kapatılmış bir bildirim okunmuş olsa bile kapatılmış sayılır.

- `Storage::notification_center` en yeni önce sıralı bir pencere döner (en çok `MAX_CENTER_WINDOW = 500`), eşleşen toplamı, sekme sayaçlarını ve `through` (tüm tablonun en büyük makbuzu) değerini birlikte okur. Tüm geçmiş belleğe alınmaz.
- Arama yalnızca proje adı ve kaydedilmiş güvenli içerik (soru, başlık, seçenek, izin özeti) üzerindedir; en çok `MAX_SEARCH_CHARS = 64` karakter, `LIKE` jokerleri kaçışlıdır.
- `WriteTransaction::change_notifications` dört eylem yapar: `MarkRead`, `MarkUnread`, `Dismiss`, `Delete`. Hedef bir makbuz listesidir (en çok `MAX_BULK_RECEIPTS = 500`, tek işlem) ya da `through` ile sınırlı bir filtredir (her çağrı en çok `BULK_CHUNK = 500` satır, `more` döner).
- **Silme kalıcıdır ve okundu/kapatıldı'dan bağımsızdır.** Satır `notifications` tablosundan silinir; migration 006'daki üç içerik tablosu `ON DELETE CASCADE` ile aynı işlemde temizlenir. Oturum anlık görüntüleri, ajan durumları, PanelTrust ve hook ayarları bu işlemlerin dışındadır.
- Okundu ve kapatma yalnızca henüz o durumda olmayan satırları değiştirir ve zamanı korur. "Kapatmayı geri al" yoktur.


## Migration 007 ve 008 (KL-014G.2)

- **007 `session_agents`:** sağlayıcının bildirdiği devam eden alt ajanlar.
  - Oturum başına en çok 8 kayıt (`position` 0–7).
  - `agent_id` 1–128 bayttır; `kind` 1–4 aralığındadır (subagent, workflow, teammate, bulut oturumu). Ad isteğe bağlıdır ve en çok 64 bayttır.
  - Bir oturumun her yeni raporu, o oturumun eski listesinin yerine geçer.
  - Oturum silinince satırlar `ON DELETE CASCADE` ile silinir.
- **008 `session_labels`:**
  - Her oturum, proje anahtarı içinde kalıcı bir sıra numarası alır (`ordinal`).
  - Kullanıcının verdiği ad isteğe bağlıdır ve en çok 64 karakterdir.
  - `hidden_utc` "Oturumu temizle" ile gizlemeyi tutar. Gizlemede hiçbir şey silinmez; oturumun bir sonraki olayı onu yeniden gösterir.
  - Proje anahtarı ilk çalışma klasöründen türetilir: `/` → `\`, sondaki ayırıcı atılır, küçük harfe çevrilir.
  - Migration, mevcut oturumları proje başına satır sırasıyla numaralar. Yükseltme ve sınır regresyon testleri vardır.
- **Unutma (`forget_sessions`):** bitmiş oturumları kalıcı siler. Bağlı bildirimler, içerikleri, ajanlar ve etiketler aynı işlemde cascade ile silinir. Açık oturumlar hiçbir zaman silinmez.
- **Saklama süresi:** 7 ya da 30 gün olarak Ayarlar ekranından okunur (`ReadRetention`, salt okunur) ve yazılır (`set_retention`). Mevcut temizlik kuralı değişmedi.
- **Bildirim merkezi Geçmiş sekmesi:** `ReadFilter::ReadOrDismissed` (`read_at_utc IS NOT NULL OR dismissed_at_utc IS NOT NULL`) ile okunur. Veri migration'ı gerekmedi; eski kapatılmış bildirimler Geçmiş'te görünür.

## Migration 009, 010 ve 011 (KL-014G.3)

- **009 plan limitleri ve sohbet başlıkları:**
  - `usage_accounts` hesabı 64 haneli opak bir anahtarla (özet ya da yapılandırma kimliği) ve bir sıra numarasıyla tutar. E-posta, ad ve jeton saklanmaz.
  - `usage_windows` hesap ve dönem başına son okunan değeri, sıfırlanma zamanını ve okunma zamanını tutar. Eksik sıfırlanma zamanı `NULL` kalır. Hesap sorgusunda yer almayan bir dönem silinir; sıfırlanma zamanı geçmiş olan ise bir dönem boyu daha saklanır, çünkü yenilenme ancak onunla karşılaştırılarak doğrulanabilir.
  - `usage_notices` hangi eşiğin (75, 90, 100) ve hangi yenilenmenin duyurulduğunu tutar; aynı duyuru iki kez çıkmaz. `usage_settings` duyuru tercihidir.
  - `session_titles` sağlayıcının sohbet başlığını tutar (1–64 karakter). Oturum silinince cascade ile silinir.
- **010 oturumu olmayan bitişler:** yalnızca sırasız `SessionEnd` olayından oluşmuş, durumu ve etkinliği hiç olmamış oturumları siler. Kullanıcının adlandırdığı, sağlayıcı başlığı olan, başka bir olayı ya da güvenilir sırası bulunan oturumlar kalır. Koordinatör artık böyle kayıt oluşturmaz.
- **011 Claude hesap sorgusu:** `usage_sources` tek satırdır ve kullanıcının Claude hesabına limit sorulmasına izin verip vermediğini tutar. Varsayılan kapalıdır.

## Migration 012 (KL-014G.4)

- **`session_stops`:** kullanıcının durdurduğu oturumları işaretler. `sessions.state` sütunu yeni bir değer almaz: durdurulan oturum 0 (bilinmiyor) olarak saklanır ve bu tablodaki satır onu "durduruldu" yapar. Eski satırlar bu yüzden anlamını korur. Durum değişince satır aynı işlemde silinir; oturum silinince cascade ile gider.
- Durdurulan turun kimliği, varsa, `session_attention_turns` tablosunda tutulur. Böylece yeniden başlatmadan sonra da o turun geç gelen `Stop`u tanınır.

## Migration 013 (KL-015A)

- **`onboarding`:** ilk kurulumun ilerlemesini tek satırda tutar: durum, adım, atlanan adımlar, akış sürümü, başlama ve bitiş zamanı. Kişisel veri ve tercih içermez. Kurallar [ONBOARDING.md](ONBOARDING.md) belgesindedir.
- Yükseltilen veritabanında satır "gerekmiyor", bu açılışta oluşturulan veritabanında "başlamadı" olarak yazılır. Başka bir tablo değişmez.
- Testler v12'den yükseltmeyi, hatada geri almayı, migration öncesi kopyayı, bu kopyadan dönüşü ve `integrity_check` sonucunu kapsar. Hepsi geçici dizinlerde çalışır.

## Migration 014 (KL-018.1)

- **`session_tasks`:** Claude'un son `Stop` olayında bildirdiği süren arka plan işleri. Satırda işin kimliği (1–128 bayt), türü, ilk görüldüğü zaman ve bağımsız sayılıp sayılmadığı bulunur. Komutun kendisi, açıklaması ve çıktısı saklanmaz.
- Uygulama oturum başına en çok 8 iş yazar. Liste her yeni `Stop`ta değiştirilir; oturum silinince cascade ile gider.
- `session_attention_turns` artık biten turun kimliğini de tutar. Böylece yinelenen `Stop`, yeniden başlatmadan sonra da ikinci bildirim üretmez. Yükseltmeden önce bitmiş oturumlarda bu kimlik yoktur; ilk yeni `Stop`la dolar.

**Eski sürüme dönüş.** Eski Klauvie, kendisinden yeni bir veritabanını "daha yeni sürüm" diye reddeder ve değiştirmez. Uygulamada geri yükleme düğmesi yoktur, çünkü eski kopya sonradan silinen kayıtları içerebilir. Dönüş elle yapılır:

1. Klauvie'yi tepsi simgesinden **Çıkış** ile kapat.
2. `%LOCALAPPDATA%\Klauvie\data` klasöründe `klauvie.db` dosyasını, varsa `klauvie.db-wal` ve `klauvie.db-shm` ile **birlikte** başka bir klasöre taşı. Silme: yükseltmeden sonraki veriler yalnızca buradadır ve `-wal` dosyası da veri içerebilir.
3. Yükseltme tarihli `pre-migration-*.db` dosyasını aynı klasörde kopyala ve kopyanın adını `klauvie.db` yap. Özgün dosya kalsın.
4. Eski Klauvie'yi aç.

Yükseltmeden sonraki oturumlar, bildirimler, ayarlar ve onaylar bu kopyada yoktur. Yükseltmeden sonra silinen veya geri alınan kayıtlar ise geri gelir; bağlantı onaylarını yeniden kontrol et. Yeni sürüme dönüldüğünde migration yeniden çalışır.

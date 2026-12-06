# KL-005 · SQLite deposu ve olay hattı

`klauvie-storage` domain oturumlarını, normalize edilmiş olayları ve core bildirim türlerini yerel SQLite dosyasına yazar. Windows’ta `Storage::open_default()` veri dizini olarak `%LOCALAPPDATA%\Klauvie\data` ve dosya olarak `klauvie.db` kullanır. Testler `Storage::open` ile ayrı geçici dizinler açar.

## Dosya izinleri ve migration

Windows’ta yeni dizine yalnızca işlem sahibinin SID’sini içeren, alt dosyalara miras kalan korumalı DACL uygulanır. Açılışta dizin, veritabanı ve mevcut WAL, SHM ve journal dosyaları denetlenir. Unix’te aynı kullanıcıya ait dizinlerde `0700`, dosyalarda `0600` aranır. Uygunluğu doğrulanamayan bir dosya kullanıma açılmaz. Yerel dosya sistemi gerekir. Aynı Windows hesabındaki süreçler ve yönetici yetkisi bu sınırın dışındadır. Dosyalar ve yedekler uygulama düzeyinde şifrelenmez. [Windows dosya güvenliği](https://learn.microsoft.com/windows/win32/fileio/file-security-and-access-rights)

Bağlantı WAL, `synchronous=FULL`, etkin foreign key, 500 ms busy timeout ve bellek içi geçici SQLite deposu kullanır. V1 kurulumunda ilk tablo oluşmadan incremental auto-vacuum etkinleştirilir. `application_id`, `user_version`, migration tablosu ve sürüme ait şema tanımı açılışta denetlenir. Mevcut bir DB önce salt okunur değerlendirilir ve daha yeni sürüm reddedilir. Şema komutları bir transaction içinde uygulanır. Mevcut sürüm yükseltilirken yazıcı kilidi tutulur ve ikinci bağlantı SQLite Backup API’siyle commit edilmiş sayfaları aynı özel dizindeki `pre-migration-*.db` dosyasına kopyalar. Hata halinde migration geri alınır ve varsa yedek korunur. [SQLite PRAGMA](https://www.sqlite.org/pragma.html) · [SQLite Backup API](https://sqlite.org/c3ref/backup_finish.html)

## Rust sözleşmesi

- `Storage::transaction` bir olay, son oturum özeti ve bildirimi atomik olarak yazabilir. İlk adım `insert_event` olabilir. Depo `Duplicate` döndürürse çağıran özet ve bildirim güncellemesini atlayabilir. Oturum foreign key’i commit sırasında doğrulanır.
- Oturum kimliği sağlayıcı ve gerçek session ID çiftidir. Configuration ve workspace bilgilerinin ayrı sütunları vardır. `LastKnownSession` diskten yüklenen özeti ifade eder. Oturumun şu an etkin olup olmadığını çalışma zamanı yeniden doğrular.
- SQLite olaylara kalıcı `receipt_order` atar. Sıra commit edilen olaylar için yeniden açılışta devam eder ve silinmiş değerler yeniden kullanılmaz. UTC zamanları Unix epoch’tan itibaren işaretli mikrosaniye olarak saklanır. Güvenilir sağlayıcı kimliği oturum kapsamında tekrar ayıklanır. Kimliksiz olaylar ayrı kalır. Aktivite kategorisi saklanır ve araç adı kalıcı veriye girmez.
- Bildirim geçmişi ve dismissal yapılmamış aktif bildirimler ayrı sorgulanabilir. `read_at` ve `dismissed_at` birbirinden bağımsızdır. Olay ve bildirim sayfaları receipt sırasına, son oturum sayfaları kalıcı satır kimliğine göre ilerler. Ayarlarda 7 ve 30 gün seçenekleri bulunur. Başlangıç değeri 7 gündür.

## KL-005B · Transactional Event Pipeline

`PersistentEventReceiver` kimliği doğrulanan hook gövdesini mevcut `PanelTrust` kurallarıyla değerlendirir. `EventCoordinator` SQLite bağlantısını tek yazıcı iş parçacığında tutar. Yazıcı SQLite’ın verdiği receipt ile mevcut core state machine’den bir oturum geçişi hesaplar. Olayı, özeti, güvenilir sıra eşiğini ve varsa bildirimi aynı transaction’da yazar. Başarılı commit sonrası Registry önbelleği ve canlı bildirim kuyruğu güncellenir. Commit hatasında Registry ve bildirim kuyruğu ilerlemez. `PipelineStatus` storage hatasını ve kayıp RAM batch sayısını bildirir.

- V2, son güvenilir sağlayıcı sırasını oturum başına saklar. V1 yükseltmesinde mevcut olaylardaki en büyük güvenilir sıra değerinden doldurulur. Önceki olay satırı silinse bile oturum durduğu sürece eşik korunur. Registry, bir oturumun sonraki olayı geldiğinde özeti ve eşiği SQLite’tan alır. Yerel receipt sırası, sağlayıcı sırasından bağımsızdır.
- Kuyrukta en çok 128 iş bulunur. Bunların en çok 96’sı normal iş olabilir. P1 ve P2 farklı oturumların P3 kayıtlarının önüne geçebilir. Aynı oturumdaki önceki P3 kayıtları önemli olayla tek transaction’da işlenir. Normal batch en çok 16 kaydı ve yaklaşık bir saniyelik beklemeyi hedefler. Sekiz önemli işten sonra süresi dolmuş normal batch’e, sekiz P1’den sonra uygun P2’ye sıra verilir. Geçerli transaction bitmeden öncelik değişmez.
- SQLite kilit beklemesi yazıcıda 100 ms ile sınırlıdır. IPC sınırı 500 ms’dir. Yavaş disk I/O’su bu süreden uzun sürerse pipe beklemeyi kesebilir. Yazıcıdaki işlem kendi sonucuna kadar devam eder. Başarılı commit sonrasında ACK kopsa bile dayanıklı kayıt SQLite’ta kalır.
- Canlı bildirim kuyruğu 128 öğe tutar. Doluysa taşma sayacı artar ve bildirim SQLite üzerinden okunabilir. B aşamasında panel doğrulama aracı için KL-004 RAM alıcısı da kullanılabilir. Kalıcı çalışma için `PersistentEventReceiver` seçilir. [IPC sonuçları](IPC.md)

## Sonraki aşamaların kabul kriterleri

- **KL-005C retention.** Bildirim kapanana kadar aktif kalır. Bir retention çalışması, `session_events` veya `sessions` üzerindeki `ON DELETE CASCADE` yoluyla aktif P1/P2 bildirimini silemez. 7 ve 30 gün sınırlarında, okunmuş fakat kapatılmamış bildirimler dahil, aktif bildirimin ve gerekli bağlı kayıtların korunduğu test edilir.
- **KL-005C sorguları.** Olay geçmişi en yeni receipt önce döner. Bildirimlerde önce P1, sonra P2 gelir. Her öncelik grubunda en yeni kayıt önce gelir ve receipt sırası eşit UTC zamanlarını ayırır. Cursor testleri sayfa sınırlarında tekrar ve atlama olmadığını doğrular.
- **KL-005E migration regresyonu.** Gerçek V1 fixture V2’ye başarıyla yükseltilir. Sonrasında kayıtlar, ilişkiler, bildirim okuma/kapatma zamanları, ayarlar, sıra eşiği ve tutarlı yedek doğrulanır. Tekrar açılışta migration yeniden uygulanmaz.

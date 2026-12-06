# KL-005A · SQLite deposu

`klauvie-storage` domain oturumlarını, normalize edilmiş olayları ve core bildirim türlerini yerel SQLite dosyasına yazar. Windows’ta `Storage::open_default()` veri dizini olarak `%LOCALAPPDATA%\Klauvie\data` ve dosya olarak `klauvie.db` kullanır. Testler `Storage::open` ile ayrı geçici dizinler açar.

## Dosya izinleri ve migration

Windows’ta yeni dizine yalnızca işlem sahibinin SID’sini içeren, alt dosyalara miras kalan korumalı DACL uygulanır. Açılışta dizin, veritabanı ve mevcut WAL, SHM ve journal dosyaları denetlenir. Unix’te aynı kullanıcıya ait dizinlerde `0700`, dosyalarda `0600` aranır. Uygunluğu doğrulanamayan bir dosya kullanıma açılmaz. Yerel dosya sistemi gerekir. Aynı Windows hesabındaki süreçler ve yönetici yetkisi bu sınırın dışındadır. Dosyalar ve yedekler uygulama düzeyinde şifrelenmez. [Windows dosya güvenliği](https://learn.microsoft.com/windows/win32/fileio/file-security-and-access-rights)

Bağlantı WAL, `synchronous=FULL`, etkin foreign key, 500 ms busy timeout ve bellek içi geçici SQLite deposu kullanır. V1 kurulumunda ilk tablo oluşmadan incremental auto-vacuum etkinleştirilir. `application_id`, `user_version`, migration tablosu ve sürüme ait şema tanımı açılışta denetlenir. Mevcut bir DB önce salt okunur değerlendirilir ve daha yeni sürüm reddedilir. Şema komutları bir transaction içinde uygulanır. Mevcut sürüm yükseltilirken yazıcı kilidi tutulur ve ikinci bağlantı SQLite Backup API’siyle commit edilmiş sayfaları aynı özel dizindeki `pre-migration-*.db` dosyasına kopyalar. Hata halinde migration geri alınır ve varsa yedek korunur. [SQLite PRAGMA](https://www.sqlite.org/pragma.html) · [SQLite Backup API](https://sqlite.org/c3ref/backup_finish.html)

## Rust sözleşmesi

- `Storage::transaction` bir olay, son oturum özeti ve bildirimi atomik olarak yazabilir. İlk adım `insert_event` olabilir. Depo `Duplicate` döndürürse çağıran özet ve bildirim güncellemesini atlayabilir. Oturum foreign key’i commit sırasında doğrulanır.
- Oturum kimliği sağlayıcı ve gerçek session ID çiftidir. Configuration ve workspace bilgilerinin ayrı sütunları vardır. `LastKnownSession` diskten yüklenen özeti ifade eder. Oturumun şu an etkin olup olmadığını çalışma zamanı yeniden doğrular.
- SQLite olaylara kalıcı `receipt_order` atar. Sıra commit edilen olaylar için yeniden açılışta devam eder ve silinmiş değerler yeniden kullanılmaz. UTC zamanları Unix epoch’tan itibaren işaretli mikrosaniye olarak saklanır. Güvenilir sağlayıcı kimliği oturum kapsamında tekrar ayıklanır. Kimliksiz olaylar ayrı kalır. Aktivite kategorisi saklanır ve araç adı kalıcı veriye girmez.
- Bildirim geçmişi ve dismissal yapılmamış aktif bildirimler ayrı sorgulanabilir. `read_at` ve `dismissed_at` birbirinden bağımsızdır. Olay ve bildirim sayfaları receipt sırasına, son oturum sayfaları kalıcı satır kimliğine göre ilerler. Ayarlarda 7 ve 30 gün seçenekleri bulunur. Başlangıç değeri 7 gündür.

KL-005A veri katmanıdır. Çalışma zamanı koordinasyonu, ACK değişikliği, retention uygulaması ve yedek rotasyonu sonraki aşamalarda bağlanır.

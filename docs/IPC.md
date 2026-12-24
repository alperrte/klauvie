# Windows IPC · KL-004 ve KL-005B

Hook sağlayıcıdan en çok 1 MiB JSON alır. İletilen metaveri oturum kimliğini, çalışma dizinini ve sınıflandırılmış olay türünü içerir. Claude boş çıktı ve sıfır çıkış kodu alır. Codex, `Stop` dahil `{}` ve sıfır çıkış kodu alır. Her iki çıktı izin kararını sağlayıcıya bırakır.

İletişim için Windows logon SID’sine izin veren korumalı DACL kullanılır. Named Pipe uzak istemcileri reddeder; ilk örnek bayrağı var olan bir adın üzerine bağlanmayı engeller. Sabit logon kapsamlı kilit, iki Klauvie alıcısının aynı kimlik bilgisi girişini sahiplenmesini önler. Olay kanalı her başlangıçta rastgele 128 bit adres kullanır. [Named Pipe erişim hakları](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights) · [CreateNamedPipeW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-createnamedpipew)

Windows Credential Manager’da yalnızca Klauvie’ye ayrılmış ve `Session` kalıcılığında adres ve 256 bit anahtar tutulur. Önceden açık hook süreçleri anahtarı ihtiyaç anında kendi Windows oturumlarından okur. Normal kapanış anahtarı siler. Beklenmedik kapanışta eski adres dinlenmez, yeni alıcı farklı adres ve anahtar üretir. Aynı Windows kullanıcısının aynı logon oturumundaki kötü amaçlı bir süreç anahtara erişebilir. Yönetici ve aynı logon yetkisi güven sınırının dışındadır. [Credential Manager oturum kalıcılığı](https://learn.microsoft.com/en-us/windows/win32/api/wincred/ns-wincred-credentialw)

| Protokol v1/v2 sırası | İçerik |
| --- | --- |
| İstemci → alıcı | Sürüm baytı ve rastgele istemci nonce’u |
| Alıcı → istemci | Rastgele alıcı nonce’u ve BLAKE3 anahtarlı doğrulama etiketi |
| İstemci → alıcı | İstemci doğrulama etiketi, ardından 32 bit big-endian uzunluk, en fazla 4 KiB gözlem ve gövde etiketi |
| Alıcı → istemci | Uygulamanın ACK kodu ve doğrulama etiketi |

İstemci geçerli ACK’i okuyunca bir kapanış baytı gönderir. Alıcı bağlantıyı süre sınırı içinde kapatır.

Karşılıklı doğrulama tamamlanınca alıcı sınırlı gövdeyi okur. Gövde etiketi doğrulanmadan uygulama içeriği ayrıştırılmaz. Etiketler yönü, sürümü ve oturumun nonce’larını kapsar. Bir bağlantı tek mesaj taşır. Alıcı bir bağlantı işler ve işletim sistemi aynı adlı pipe örneklerini sekizle sınırlar. Bu pay, Windows’un kapanan tanıtıcıları serbest bırakması için ayrılmıştır.

| Sonuç | Anlamı |
| --- | --- |
| `Durable` | SQLite transaction’ı tamamlandı ve Registry güncellendi. |
| `Queued` | Olay sınırlı RAM kuyruğuna kabul edildi. Ani kapanma veya batch hatası halinde kaybolabilir. |
| `DurableDuplicate` | Güvenilir sağlayıcı kimliğiyle mevcut kalıcı kayıt doğrulandı. Bildirim yeniden üretilmez. |
| `Accepted` / `Duplicate` | KL-004 RAM alıcısının eski sonuçları. Kalıcılık anlamı taşımaz. |
| `Busy` / `Rejected` | Geçici yetersizlik veya geçersiz girdi. Windows bağlantı doygunluğu ayrıca `Delivery::Busy` döndürür. |
| `Healthy` | Yerel kanal sağlık isteğine yanıt verdi. Olay kaydı oluşmaz. |
| `Timeout` / `UnknownDelivery` | Gönderim başlamadan süre doldu veya gönderim başladıktan sonra sonuç doğrulanamadı. |

Yeni forwarder v2 ile başlar. Yeni alıcı v1 istemcileri de kabul eder ve onların tanıdığı kodları kullanır. v1 istemcide `Durable` ve `Queued` için `Accepted`, `DurableDuplicate` için `Duplicate` görünür. Yeni forwarder ile yalnızca v1 bilen eski alıcı arasında kimlik doğrulama el sıkışması başarısız olur ve hook fail-open çıkar. v2 sonuçları için forwarder ve alıcı birlikte yükseltilir. Gövde gönderildikten sonra ACK kaybolursa yazıcı commit’i tamamlamış olabilir. Forwarder teslimi tekrar denemez.

Hook sürecinde Credential Manager ve bağlanma için 150 ms hedefi ve IPC işleminin tamamı için 500 ms bütçe kullanılır. Tokio pipe I/O’su iptal edilebilir. Bloklayan Windows çağrıları kısa ömürlü forwarder’ın ayrı iş parçacığında kalır, ana süreç 500 ms bütçesinde çıkar. Bu süre süreç başlangıcını ve sağlayıcının stdin yazımını içermez. Dolu pipe bağlantı kurulmadan önce bütçe içinde tekrar denenebilir. Mesaj gönderimi tekrar edilmez. Alıcı kapalıysa uygulama başlatılmaz ve disk kuyruğu oluşturulmaz.

## KL-005D · Runtime bağlantısı

Host, SQLite migration’ları ve recovery sorguları bittikten sonra Windows dinleyicisini yayınlar. Tek istemcinin kimlik doğrulama, protokol veya zaman aşımı hatası dinleyiciyi durdurmaz. Geçici dinleyici hatalarında 25, 50, 100, 200 ve 400 ms aralıklarında yeniden bağlantı denenir. Kalıcı hatada veya son denemenin başarısızlığında IPC `Unavailable` olur. Host sağlık snapshot’ında SQLite, IPC ve provider kanıtı ayrı alanlardır. Sağlık isteği yalnızca yerel kanalın yanıtını doğrular. Panel teslim durumu önceden onaylanmış configuration ve capability ile eşleşen, kalıcı olarak kaydedilmiş panel `Stop` gözleminden yükselir. Aynı kullanıcı bağlamındaki kimlik doğrulaması ve configuration etiketi tek başına bir paneli kanıtlamaz.

Exit, dinleyiciyi ve bağlantı kabulünü iptal eder. Yazıcının önceden aldığı işlem devam edebilir ve istemci ACK’i göremese bile başarılı commit SQLite’ta kalır. Provider’ın kısa IPC bütçesi ve fail-open hook çıkışı korunur.

## KL-010 · Bildirim içeriği

Gözlem mesajı isteğe bağlı, sınırlı bir `content` alanı taşır. Mesajın tamamı 4096 bayt sınırını aşarsa forwarder içeriği adım adım küçültür: önce seçenek açıklamaları, sonra seçenekler, sonra ilk soru dışındakiler çıkarılır. İzin özetinde açıklama çıkarılır. Yine sığmazsa içerik hiç gönderilmez ve olayın kendisi her durumda iletilir. Alıcı içeriği domain kurucularıyla yeniden temizler ve sınırlar. Olay türüyle uyuşmayan veya bir kuralı bozan içerik tümüyle atılır, bildirim genel metinle devam eder.

## KL-011 · Bildirim merkezi komutları

İki yeni tipli komut vardır. İkisi de yalnızca ana pencerenin yetki dosyasında (`allow-notification-center`, `allow-change-notifications`) açıktır; başka komut, olay veya dosya yetkisi eklenmedi.

| Komut | Girdi | Çıktı |
| --- | --- | --- |
| `notification_center` | `CenterQuery`: `filter` (durum, sağlayıcı, proje **adı**, tür, `since` dahil / `until` hariç, arama) ve `limit` (1–500) | `CenterView`: en yeni önce `items`, eşleşen `total`, `more`, `canGrow`, `through`, sekme sayaçları (`counts`: sekme dışındaki filtrelerle, `totals`: tüm geçmiş) ve proje listesi |
| `change_notifications` | `NotificationChange`: `action` (`markRead`, `markUnread`, `dismiss`, `delete`) ve `target` | `ChangeOutcome`: `affected` ve `complete` |

- **Hedef.** `receipts` en çok 500 makbuz taşır ve tek atomik işlemdir. Makbuzlar yalnızca bu arayüze gösterilmiş olanlardan olmalıdır; bilinmeyen bir makbuz isteğin tamamını `NotFound` ile reddeder, hiçbir şey değişmez. `matching` bir filtre ve `through` taşır; `through` arayüzün okuduğu en yeni makbuzdur, daha yenisi (okumadan sonra gelen bildirimler) asla değişmez. Filtre en çok 500'lük atomik parçalar halinde uygulanır. Süre bütçesi biterse yazılan parçalar kalır ve `complete: false` döner; arayüz bunu "kısmen yapıldı" diye söyler.
- **Bayat makbuz.** Silinmiş ya da zaten o durumda olan bildirim sayıya girmez. Eşzamanlı iki değişiklikte ikincisi 0 satır etkiler ve hata değildir. Arayüz "değiştirilecek bir şey yoktu" der.
- **Güvenlik.** Proje filtresi yol değil ad taşır; arama 64 karakterle sınırlıdır; zaman damgalarını ve zamanı arayüz değil bu süreç koyar. Hiçbir komut oturum, ajan durumu, PanelTrust kaydı veya hook yapılandırması değiştirmez.
- Hata alanları: `InputField` `Query`, `Range`, `Window` ve `Selection` değerleriyle genişledi. Sözleşme örneği `crates/klauvie-app/tests/contract/center.sample.json` dosyasındadır ve Rust ile TypeScript testlerinde aynı JSON okunur.


## KL-012 · Masaüstü popup komutları ve olayları

Popup ayrı bir pencere (`popup` etiketi) ve ayrı bir yetki dosyasıdır (`capabilities/popup.json`). Ana pencerenin yetkisi genişlemedi; popup ana pencerenin komutlarını çağıramaz.

| Komut | Girdi | Çıktı | Not |
| --- | --- | --- | --- |
| `popup_current` | yok | `PopupView` ya da `null` | Pencere açılırken ilk durumu okur. |
| `popup_open` | `id` | `null` | Popup'ı kapatır, **yalnız o makbuzu okundu işaretler** (en iyi çaba), ana pencereyi öne getirir ve ana pencereye `popup://open` gönderir. Tek okundu yapan popup eylemi budur (`popup_go` yalnızca başarılı olursa yapar). |
| `popup_go` | `id` | `null` ya da `open_session` ile aynı nedenli hata | O an gösterilen bildirimin **kendi oturumunu** VS Code'da gösterir; ana pencere açılmaz. Arayüz oturum kimliği göndermez, oturumu servis bilir. VS Code oturumu gerçekten gösterdiyse popup kapanır ve yalnız o makbuz okundu olur. Aksi halde popup nedeniyle kalır (en az 8 sn), bildirim okunmamış kalır. Limit bildirimleri ve görünmeyen makbuz `NotFound` alır. |
| `popup_close` | `id` | `null` | Popup'ı kapatır. Bildirim okunmamış kalır. |
| `popup_hold` | `id`, `held` | `null` | İşaretçi popup üzerindeyken süre durur (12 sn'lik kira; hareket ettikçe yenilenir), ayrılınca yeniden başlar. Kira dolarsa geri sayım kendiliğinden sürer. |

- **Bastırma.** `RuntimeService::popup_suppress(bool)` bir IPC komutu değildir (yeni yetki yok); yalnızca kabuk tarafından çağrılır. Ana pencere ekrandayken popup yaşam döngüsünü durdurur ve kuyruğu boşaltır, geri oynatma yoktur.
- **Yetki.** Popup penceresi yalnızca `core:event:allow-listen`, `core:event:allow-unlisten` ve bu beş komutu alır. Dosya, kabuk, pencere, yol ve diğer çekirdek yetkileri yoktur; `tests/capability.rs` bir anlık görüntüyle bunu sabitler. Komutlar yalnızca makbuz taşır. `popup_open` makbuz o an gösterilen popup'la eşleşmezse `NotFound` ile reddedilir (ana pencere hiç yönlendirilmez); gecikmiş ya da tekrarlanan `popup_close` ve `popup_hold` zararsızdır ve hiçbir şeyi değiştirmez.
- **Olaylar.** `popup://update` yalnızca popup penceresine tam `PopupView` taşır. `popup://open` yalnızca ana pencereye makbuz dizgesi taşır. İkisi de arayüzde doğrulanır; sözleşmeye uymayan yük yok sayılır.
- **Gizlilik.** `PopupView` yalnızca `receipt`, `priority`, `kind`, `provider`, `project` (ad, yol değil) ve `more` taşır. Soru, seçenek, komut ya da başka sağlayıcı metni popup'a hiç gönderilmez. Örnek: `crates/klauvie-app/tests/contract/popup.sample.json`; Rust ve TypeScript testleri aynı JSON'u okur.


## KL-014G.2 · Oturum ve saklama komutları

Bu komutlar yalnızca ana pencerenin yetki dosyasında açıktır: `allow-rename-session`, `allow-hide-session`, `allow-forget-sessions`, `allow-retention` ve `allow-set-retention`. Popup yeteneği değişmedi.

| Komut | Girdi | Çıktı |
| --- | --- | --- |
| `rename_session` | `SessionRef` ve `name: string \| null`. Boş metin adı kaldırır; ad en çok 64 karakterdir ve Rust'ta doğrulanır | `MutationOutcome` |
| `hide_session` | `SessionRef` | `MutationOutcome` |
| `forget_sessions` | `ForgetTarget`: `session` (bitmiş tek oturum) ya da `history` (açık olmayan bütün oturumlar) | `ChangeOutcome` |
| `retention` | — | `Retention` (`seven` ya da `thirty`) |
| `set_retention` | `Retention` | — |

- `notification_center` artık `status: earlier` değerini de kabul eder. Bu değer okunmuş veya kapatılmış bildirimleri seçer.
- Hiçbir komut PanelTrust kaydını, hook ayarlarını veya sağlayıcı oturumlarını değiştirmez.

## KL-014G.3 · Plan limitleri

| Komut / olay | Girdi | Çıktı |
| --- | --- | --- |
| `usage_limits` | — | `UsageView`: saklanan son değerler ve değer yoksa nedeni. Sağlayıcıya istek göndermez |
| `set_usage_notices` | `enabled: bool` | — |
| `set_claude_limits` | `enabled: bool` | `TrustView` (`claudeLimits`). Onaylı bir Claude bağlantısı yoksa `trust/notApproved` |
| `notice://live` | — | Ana pencere açıkken gelen canlı bildirim veya limit duyurusu, `PopupView` biçiminde (`more: 0`); yalnızca ana pencereye gider. Bir duyuru ya buraya ya popup'a gider, ikisine birden gitmez |

- Üç komut da yalnızca ana pencerenin yetki dosyasındadır (`allow-usage-limits`, `allow-set-usage-notices`, `allow-set-claude-limits`).
- Popup artık oturum bildirimi veya limit duyurusu taşıyabilir. Popup komutları bu yüzden makbuz yerine popup kimliğini (`id`) alır. Limit popup'ı açılınca hiçbir oturum bildirimi okundu sayılmaz; ana pencere panoya geçer.
- Hiçbir yanıtta hesap kimliği, e-posta veya jeton yoktur. Örnekler: `usage.sample.json`, `popup-limit.sample.json`.

## KL-014G.3 · Oturuma git ve VS Code köprüsü

`open_session` komutu (`SessionRef` alır, yalnızca ana pencerede açıktır) ve popup'ın `popup_go` komutu aynı `SessionOpener`'ı kullanır; aynı anda tek bir istek yürür. `open_session` yalnızca arayüze gösterilmiş bir oturumu kabul eder: panoda, oturum çekmecesinde ya da Bildirim Merkezi'nin son okumasındaki bir bildirimde. Kimlik, bildirimle birlikte saklanan sağlayıcı ve oturum kimliğidir; proje adıyla eşleştirme yapılmaz. Merkezden bilinen oturum yalnızca buraya açılır; adlandırma ve gizleme onu kabul etmez. Yanıt başarı ya da nedeni belli bir hatadır.

Klauvie ile VS Code pencereleri port açmadan, `%LOCALAPPDATA%\Klauvie\bridge` altındaki küçük dosyalarla konuşur. Klasör, Klauvie'nin yalnızca bu Windows kullanıcısına açık dizininin içindedir.

| Klasör | Yazan | İçerik |
| --- | --- | --- |
| `windows/` | Eklenti | Pencere başına bir kayıt: süreç kimliği, klasörler, sağlayıcı eklentileri, açık Codex sekmelerinin kimlikleri |
| `requests/` | Klauvie | `<istek>.<pencere>.ask.json` (göster ya da başlıkları sor) ve `<istek>.<pencere>.go.json` (onay) |
| `replies/` | Eklenti | `ready`, `opened`, nedeniyle `refused` ya da `titles` |

- İki taraf da dosyaları güvenilmez sayar: en çok 16 KB, sabit sürüm, UUID biçimli kimlikler, dosya adıyla eşleşen içerik. Bağlantı (link) ve klasörler okunmaz. Hiçbir ileti komut, bağlantı ya da açılacak yol taşıyamaz.
- İstek en çok 30 saniye geçerlidir. Dosya işlenmeden önce silinir ve istek kimliği hatırlanır; tekrar oynatılan istek etkisizdir. `go` yalnızca o pencerenin `ready` dediği istek için bir kez geçerlidir.
- Kapanmış pencerelerin kayıtları süreç kimliğiyle ayıklanır.
- Eklenti klasörü olay tabanlı izler, yoklama yapmaz. Klauvie yalnızca bir istek sürerken yanıt bekler.
- Başlık isteği yalnızca `customTitle` döndürür; istem metni köprüden geçmez.
- **Bilinen sınır:** aynı Windows kullanıcısıyla çalışan başka bir program bu dosyaları yazabilir. En fazla var olan bir sohbeti gösterebilir, bir pencereyi öne getirebilir ya da sorulan bir oturuma yanlış başlık verebilir.

**Test IPC ad alanı (`isolated-tests`).** Testler eskiden üretimdeki kira borusuna ve kimlik bilgisine bağlanıyordu. Uygulama açıkken bu yüzden erişim reddi alıyorlardı. Uygulama kapalıyken ise sahibin gerçek hook olaylarını alıyor ve bitişte üretim kimlik bilgisini siliyorlardı. Artık test derlemeleri ayrı bir `.test` kapsamı kullanır:

- Bu kapsamı `klauvie-ipc` içindeki `isolated-tests` özelliği açar. Özellik yalnızca `klauvie-hook`'un dev-dependency'sidir.
- Release derlemesinde açılırsa `compile_error!` verir.
- Normal derlemelerde, CI'da ve dağıtımda kapalıdır.

## KL-015A · İlk kurulum komutları

Üçü de yalnızca ana pencereye açıktır.

| Komut | Girdi | Yanıt |
| --- | --- | --- |
| `onboarding` | Yok | `OnboardingView`: `status`, `step`, `skipped`, `newerAvailable` |
| `change_onboarding` | `change`: `start`, `advance{from}`, `skipStep{from}`, `skipAll`, `complete`, `restart` | Yeni `OnboardingView` |
| `environment` | Yok | `EnvironmentView`: program ve eklenti bulguları, bulunan yapılandırmalar ve hook durumları |

- Bilinmeyen alan ve değerler reddedilir. Kayıtlı ilerlemeye uymayan eylem `onboardingMoved` hatası döndürür ve hiçbir şeyi değiştirmez.
- Zamanı Rust belirler, arayüzden alınmaz.
- `environment` yol, kullanıcı adı veya dosya içeriği döndürmez. Yapılandırma, `panel_trust` ile aynı kimliği taşır.
- `panel_trust` yanıtındaki her yapılandırma artık hazır bir bağlantı durumu ve ayrı bir `liveVerified` alanı içerir ([ONBOARDING.md](ONBOARDING.md)).

## KL-015C · Klauvie Bridge komutları

İkisi de yalnızca ana pencereye açıktır.

| Komut | Girdi | Yanıt |
| --- | --- | --- |
| `install_bridge` | `editors`: `stable`, `insiders` | Boş yanıt veya `bridge` hatası: `packageMissing`, `noEditor`, `refused`, `unfinished` |
| `bridge_connected` | Yok | Açık bir VS Code penceresi şu an yanıt veriyorsa `true` |

- Arayüz yol, komut veya paket adı gönderemez; bunları Rust bulur.
- `environment` yanıtındaki `bridgeTargets`, kurulumun yapılabileceği VS Code'ları ve eklentilerinin durumunu verir.

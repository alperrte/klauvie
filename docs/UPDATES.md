# Güncelleme sistemi

Klauvie yeni sürümü GitHub Releases'ta arar, imzalı paketi kullanıcı isterse indirir ve kullanıcı onaylayınca kurar. Bu belge çalışan davranışı anlatır (KL-018B, 25 Aralık 2026). Yayın adımları [CI_CD.md](CI_CD.md), kurulum paketi [INSTALLATION.md](INSTALLATION.md) içindedir.

**Bugünkü durum:** kod hazırdır. Henüz yayımlanmış sürüm ve üretim anahtarı yoktur. Anahtar eklenene kadar derlenen her kopya yalnızca sürüm kontrolü yapar ve indirme düğmesi göstermez.

## 1. Kullanıcının gördüğü

Ayarlar → Hakkında → **Güncellemeler**.

1. **Kontrol.** Klauvie açıldıktan 10 saniye sonra, sonra da en çok 24 saatte bir kendiliğinden kontrol eder. Süre son denemeden sayılır, uygulama yeniden açılınca sıfırlanmaz. "Kendiliğinden kontrol et" anahtarı bunu kapatır; **Güncellemeleri kontrol et** her zaman çalışır.
2. **Haber.** Yeni sürüm varsa Oturumlar ekranının üstünde tek satırlık bir uyarı çıkar. Popup, ses veya Windows bildirimi yoktur.
3. **İndirme.** **Şimdi güncelle** paketi indirir. İlerleme ve boyut görünür, **Vazgeç** indirmeyi keser.
4. **Kurma.** İmza doğrulanınca **Yeniden başlat ve kur** çıkar. Kullanıcı buna basmadan Klauvie kapanmaz. **Daha sonra** indirilen paketi atar; sürüm sonraki kontrolde yeniden görünür.

Kendiliğinden yapılan kontrol başarısız olursa bir şey gösterilmez. Elle yapılan kontrol nedenini söyler. Bilgisayar çevrimdışıyken kendiliğinden kontrol denenmez, bağlantı gelince yeniden planlanır.

| Durum | Ekranın söylediği |
| --- | --- |
| Hiç yayın yok | Henüz yayımlanmış sürüm olmadığı |
| Daha yeni sürüm yok | Daha yeni bir sürüm bulunmadığı. "Güncelsiniz" denmez |
| Yanıt yok, istek sınırı doldu, yanıt anlaşılmadı | Nedeni. Son kontrol zamanı değişmez |
| İmza geçmedi | Dosyanın silindiği ve hiçbir şeyin kurulmadığı. "Yine de kur" yoktur |
| Kaynak koddan derlenmiş kopya | Kendini güncellemediği |
| Açık anahtarı olmayan yayın kopyası | Kurmanın ayarlı olmadığı ve sürümler sayfası |

## 2. Sürüm nasıl seçilir

Tauri'nin güncelleyicisi yalnızca verilen adresteki sürüme bakar. GitHub'ın `releases/latest` adresi ise deneme sürümlerini atlar. Bu yüzden iki adım vardır:

1. `release_feed.rs`, Windows'un kendi `System32\curl.exe` programıyla GitHub API'sinden sürüm listesini okur: yalnızca HTTPS, yönlendirme yok, en çok 20 saniye ve 4 MB. `updates.rs` kanala uyan en büyük sürümü seçer. GitHub ağ başına saatte 60 yanıt verir; bu kullanım için yeterlidir.
2. Kullanıcı isteyince `updater.rs`, **o sürümün** `latest.json` dosyasını resmî [Tauri updater eklentisine](https://v2.tauri.app/plugin/updater/) verir. İndirme, imza ve kurulum eklentinin işidir.

Karşılaştırma SemVer 2.0'dır: `0.1.0-beta.9 < 0.1.0-beta.10 < 0.1.0`. Taslaklar ve SemVer olmayan etiketler sayılmaz. Eski sürüme dönülmez.

| `KLAUVIE_RELEASE_CHANNEL` | Kanal | Haber verilen sürümler | Kurar mı |
| --- | --- | --- | --- |
| `stable` | Kararlı | Yalnızca kararlı | Evet, açık anahtar varsa |
| `prerelease` | Deneme | Kararlı ve deneme | Evet, açık anahtar varsa |
| yok veya başka bir şey | Geliştirme | Kararlı ve deneme | Hayır |

Bir sürüm, etiketi SemVer ön sürümüyse veya GitHub'da "pre-release" işaretliyse deneme sürümüdür.

**Geliştirme sürümünden ilk betaya geçiş.** Yayından önceki yerel derlemeler kendilerine 0.1.0 diyordu; SemVer'e göre bu, `0.1.0-beta.1`'den büyüktür. Karşılaştırma bunun için gevşetilmedi. Geliştirme kopyası zaten kendini güncellemez: ilk betaya kurulum paketi çalıştırılarak geçilir. Veritabanı ve ayarlar aynı kalır. Depodaki sürüm bu yüzden `0.1.0-beta.1` yapıldı.

## 3. Güvenlik

- **İmza zorunludur** ve kapatılamaz. Eklenti, paketin minisign imzasını uygulamadaki açık anahtarla doğrular. `requireSignedVersion` açıktır: imza sürüm numarasını da taşır, bu yüzden eski ama geçerli imzalı bir paket yeni sürüm diye kurulamaz.
- **Adresler koddadır.** `latest.json` ve paket yalnızca `github.com/alperrte/klauvie/releases/download/v<sürüm>/` altından gelebilir. Yönlendirme en çok 5 kez ve yalnızca `github.com` ile `*.githubusercontent.com` adreslerine izlenir. Yalnızca HTTPS kullanılır.
- **Boyut ve süre sınırı.** Paket 200 MB'ı aşarsa veya 30 saniye hiç veri gelmezse indirme durur.
- **Arayüzün yetkisi dardır.** Eklentinin izinleri arayüze verilmez. Ana pencere yalnızca `check_for_updates`, `download_update`, `cancel_update`, `install_update` ve `update_install` komutlarını parametresiz çağırır; adres, sürüm veya dosya gönderemez. Popup'ın bu komutlara izni yoktur.
- **Sürüm notları** düz metin olarak gösterilir, en çok 4.000 bayt.
- **GitHub'a giden:** adres, sabit başlıklar ve `Klauvie` adı. Kullanıcı, bilgisayar veya kurulu sürüm bilgisi eklenmez. GitHub, her istekte olduğu gibi IP adresini görür. Hangi sürümün paketinin indirildiği adresten anlaşılır.

### İki ayrı imza

| İmza | Kim doğrular | Neyi sağlar | Durum |
| --- | --- | --- | --- |
| Tauri güncelleme imzası | Klauvie | Güncelleme bizden geldi ve değişmedi | Kod hazır, üretim anahtarı `release.ps1` ile gelir |
| Authenticode (kod imzası) | Windows | Yayıncı adı görünür; SmartScreen uyarısını azaltabilir | İlk betada yok |

Biri ötekinin yerine geçmez.

### Üretim anahtarı

Özel anahtarı ele geçiren kişi kullanıcıların bilgisayarında program çalıştırabilir. Anahtar kaybolursa kurulu kopyalar bir daha güncellenemez; kullanıcılar elle kurar.

Bütün iş tek betiktedir: `apps/desktop/scripts/release.ps1`. **Onu yalnızca proje sahibi çalıştırır**; AI aracı üretim anahtarını üretmez ve görmez.

```powershell
powershell -ExecutionPolicy Bypass -File apps\desktop\scripts\release.ps1 -Voices "<kayıtların klasörü>"
```

1. **İlk çalıştırma anahtarı üretir.** Yeri `%USERPROFILE%\Klauvie-Anahtar\klauvie-updater.key` dosyasıdır (`-KeyFile` ile değişir). Depo, OneDrive, geçici klasör ve ağ klasörü reddedilir. Klasörü yalnızca o Windows kullanıcısı açabilir. Parola en az 12 karakterdir.
2. **Var olan anahtarın üzerine yazmaz.** `tauri.conf.json` bir açık anahtar içeriyor ama özel anahtar yerinde değilse durur ve yedeği ister. Açık anahtarı `plugins.updater.pubkey` alanına kendisi yazar; bu değişiklik commit edilir.
3. **Paketi önce derler, sonra imzalar.** Özel anahtar ve parola yalnızca Tauri'nin imzalama komutu çalışırken ortam değişkenindedir. npm paketleri ve derleme betikleri onları görmez; `npm run installer`, ortamda anahtar varsa başlamaz. Anahtar ve parola ekrana, komut satırına veya günlüğe yazılmaz.
4. **Yedek:** anahtar klasörünün bir kopyası çevrimdışı bir bellekte, parola parola yöneticisinde durur. İkisi aynı yerde durmaz.

**İlk betadan önce eklenmelidir.** Anahtarsız yayımlanan bir sürüm sonradan kendini güncelleyemez. Anahtar değiştirmek için eski anahtarla imzalı bir ara sürüm yeni açık anahtarı taşır.

## 4. Kurulum anı

`install_update`, eklentinin NSIS paketini `passive` kipte başlatır: küçük bir ilerleme penceresi görünür, soru sorulmaz. Klauvie paket başlamadan önce tepsideki Çık ile aynı yoldan kapanır: olay almayı durdurur, kuyruğu yazar, SQLite'ı kapatır. Kurulumdan sonra yeni sürüm kendiliğinden açılır.

Claude ve Codex oturumları çalışmayı sürdürür. Klauvie kapalıyken gelen hook olayları kaydedilmez: `klauvie-hook.exe` olayı saklamadan ve sağlayıcıyı bekletmeden çıkar. Ekran bunu kurmadan önce söyler.

- **`klauvie-hook.exe`** aynı pakette gelir ve aynı yolda kalır, bu yüzden hook ayarları değişmez. O anda çalışıyorsa kurulum eski dosyayı kenara alıp yenisini koyar; bu da olmazsa kurulum durur ve eskisi yerinde kalır.
- **Klauvie Bridge** kendi sürümünü taşır (`BRIDGE_VERSION`). Güncelleme eklentiyi değiştirmez; Klauvie eskisini "güncel değil" gösterir ve yalnızca kullanıcı isterse kurar.
- Eklenti indirdiği paketi `%TEMP%\Klauvie-<sürüm>-updater-…` klasörüne yazar ve orada bırakır. Windows'un geçici dosya temizliği siler.

## 5. Bir şey ters giderse

| Durum | Sonuç |
| --- | --- |
| İndirme yarıda kaldı veya imza geçmedi | Paket yalnızca bellektedir ve atılır. Kurulu sürüm çalışmayı sürdürür |
| Paket başlatılamadı | Klauvie nedenini söyler; izleme kapanmışsa kendini yeniden başlatır |
| Kurulum dosyaları değiştiremedi | Eski program yerinde kalır ([INSTALLATION.md](INSTALLATION.md)) |
| Veritabanı yükseltmesi başarısız | Migration geri alınır, eski şema ve `pre-migration-*.db` kopyası kalır ([STORAGE.md](STORAGE.md)) |
| Yeni sürüm hatalı çıktı | GitHub yayını kaldırılır ve **daha büyük numaralı bir düzeltme** yayımlanır |

**Eski sürüme dönüş yoktur.** Eski Klauvie yeni şemalı veritabanını `UnsupportedSchema` ile açmaz. Migration kopyaları da kendiliğinden geri yüklenmez, çünkü sonradan silinen kayıtları geri getirebilirler.

Güncelleme yalnızca program klasörünü değiştirir. Veriler `%LOCALAPPDATA%\Klauvie`, program `%LOCALAPPDATA%\Programs\Klauvie` altındadır.

## 6. Yayımlanan dosyalar

`release.ps1` şunları `target/release/bundle/nsis` içinde üretir ve birbirine uyduğunu denetler. `node scripts/release-files.mjs <klasör>` aynı denetimi yineler. Tek başına `npm run installer -- <prerelease|stable> [--voices <klasör>]` imzasız bir paket ve özetini üretir.

| Dosya | Ne işe yarar |
| --- | --- |
| `Klauvie_<sürüm>_x64-setup.exe` | Kurulum ve güncelleme paketi |
| `….exe.sig` | Güncelleme imzası |
| `latest.json` | Sürüm, paket adresi ve imza |
| `SHA256SUMS.txt` | Bütün dosyaların özeti; elle indirenler için |

Etiket `v<sürüm>` olmalı ve dosyalar bu adlarla yüklenmelidir; kurulu kopyalar başka adresi kabul etmez.

## 7. Kaynaklar

- [Tauri updater](https://v2.tauri.app/plugin/updater/) · [Windows installer](https://v2.tauri.app/distribute/windows-installer/)
- [GitHub Releases API](https://docs.github.com/en/rest/releases/releases) · [istek sınırları](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api)
- [Semantic Versioning 2.0](https://semver.org)

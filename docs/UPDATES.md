# Güncelleme sistemi

Bu belge iki şeyi ayırır: **bugün çalışan sürüm kontrolü** ve **henüz onaylanmamış güncelleme mimarisi önerisi**. Kaynaklar 24 Aralık 2026'da okundu.

## 1. Bugün çalışan: sürüm kontrolü

Ayarlar → Hakkında → **Güncellemeleri kontrol et**.

- **Yalnızca düğmeye basınca** ağa çıkar. Açılışta, arka planda veya zamanlayıcıyla kontrol yoktur.
- Klauvie'nin GitHub deposundaki sürüm listesini okur. Adres ve başlıklar koddadır (`release_feed.rs`). Kullanıcı, bilgisayar veya kurulu sürüm bilgisi eklenmez. GitHub, her istekte olduğu gibi IP adresini görür.
- İstek Windows'un kendi `System32\curl.exe` programıyla yapılır; tam yoldan başlatılır ve kullanıcının `.curlrc` dosyası okunmaz. Yalnızca HTTPS, yönlendirme yok, en çok 20 saniye ve 4 MB. Böylece tek bir istek için HTTP kütüphanesi eklenmedi. Güncelleyici eklenince bu yolun yerini alabilir.
- **Hiçbir şey indirilmez ve çalıştırılmaz.** Yeni sürüm varsa kullanıcı sürümler sayfasını tarayıcıda açar.

| GitHub'ın yanıtı | Ekranın söylediği |
| --- | --- |
| Hiç yayın yok | Henüz yayımlanmış sürüm olmadığı |
| Daha yeni sürüm var | Sürüm numarası, deneme sürümüyse bu da |
| Daha yeni sürüm yok | Daha yeni bir sürüm bulunmadığı. "Güncelsiniz" denmez |
| Yanıt yok, istek sınırı doldu, yanıt anlaşılmadı | Nedeni. Son kontrol zamanı değişmez |

**Karşılaştırma:** SemVer 2.0 (`semver` paketi). Taslaklar ve SemVer olmayan etiketler sayılmaz, `+` sonrası derleme bilgisi sıralamayı etkilemez. Bir sürüm, etiketi SemVer ön sürümüyse veya GitHub'da "pre-release" işaretliyse deneme sürümüdür.

**Kanal** derleme sırasında `KLAUVIE_RELEASE_CHANNEL` değişkeniyle verilir:

| Değer | Kanal | Haber verilen sürümler |
| --- | --- | --- |
| `stable` | Kararlı | Yalnızca kararlı |
| `prerelease` | Deneme | Kararlı ve deneme |
| yok veya başka bir şey | Geliştirme | Kararlı ve deneme |

Yerel derleme bu değişkeni vermediği için kendini hiçbir zaman yayımlanmış sürüm gibi göstermez.

## 2. Önerilen mimari

**Durum: ÖNERİ. Kod yok, onay bekliyor.** Ön koşullar 3. bölümdedir.

Öneri: resmî [Tauri updater eklentisi](https://v2.tauri.app/plugin/updater/), GitHub Releases üzerinde duran imzalı NSIS paketi ve kanal başına bir `latest.json`. Ayrı bir sunucu gerekmez.

```
kullanıcı "kontrol et" der
  → latest.json okunur, sürüm karşılaştırılır
kullanıcı "indir" der
  → paket indirilir, ilerleme gösterilir
  → imza, uygulamadaki açık anahtarla doğrulanır (geçmezse silinir ve durur)
kullanıcı "kur ve yeniden başlat" der
  → kayıtlar kapatılır → NSIS kurar → yeni Klauvie açılır
```

### 2.1 Kararlar ve gerekçeleri

| Konu | Öneri | Gerekçe |
| --- | --- | --- |
| Sürüm kaynağı | Kararlı kanal: `releases/latest/download/latest.json`. Deneme kanalı: ayrı, sabit bir adres | GitHub'ın `latest` adresi deneme sürümlerini ve taslakları atlar. Deneme kanalı bu yüzden ayrı adres ister. Adres çalışma anında `updater_builder().endpoints()` ile seçilebilir |
| Karşılaştırma | Eklentinin varsayılanı: yalnızca daha büyük sürüm | Eski ama geçerli imzalı bir paketle geri düşürmeyi (downgrade) önler. `version_comparator` ile gevşetilmez |
| İndirme | Yalnızca kullanıcı isteyince. Yüzde, toplam boyut biliniyorsa gösterilir | Eklenti `Started` (boyut olmayabilir), `Progress` ve `Finished` olaylarını verir |
| Zaman aşımı | Açıkça verilir | Eklentide indirme için varsayılan süre sınırı yoktur |
| İmza | Eklentinin zorunlu imzası (`.sig`, minisign) | Kapatılamaz. Paket değiştirilirse veya başka anahtarla imzalanırsa kurulmaz |
| Kurulum türü | NSIS, `currentUser` | Yönetici izni istemez. MSI makine geneli kurulum içindir ve yalnızca Windows'ta derlenir |
| Kurulum klasörü | `%LOCALAPPDATA%\Programs\Klauvie` | Varsayılan klasör kullanılamaz, bkz. 2.6 |
| Kurulum modu | `passive` | Küçük bir ilerleme penceresi gösterir, soru sormaz |
| WebView2 | `downloadBootstrapper` (varsayılan) | Paket büyümez. Windows 11'de zaten kuruludur; eksikse internet ister |
| Yetki | Arayüze `updater:default` verilmez. Eklenti yalnızca Rust'tan çağrılır | DEC-022: arayüzün ağ ve süreç yetkisi yoktur. Arayüz "indir" ve "kur" der, adres veya dosya gönderemez |

### 2.2 İki ayrı imza

Bunlar birbirinin yerine geçmez:

| İmza | Kim doğrular | Neyi sağlar |
| --- | --- | --- |
| Tauri güncelleme imzası | Klauvie | Güncelleme gerçekten bizden geldi ve değişmedi |
| Authenticode (kod imzası) | Windows | Yayıncı adı görünür. SmartScreen uyarısını azaltabilir ama kaldıracağı garanti değildir |

Kod imzası için hedef SignPath Foundation'dır (DEC-017). Kabul garantisi yoktur. Kod imzası olmadan da güncelleme sistemi kurulabilir, ancak ilk kurulumda Windows uyarı gösterebilir.

### 2.3 Anahtarın saklanması

Özel anahtarı ele geçiren kişi, paketi kullanıcılara ulaştırabilirse onların bilgisayarında program çalıştırabilir. Anahtar kaybolursa kurulu kopyalar bir daha güncellenemez; kullanıcıların elle kurması gerekir.

- Anahtar parolalı üretilir. **Proje sahibi üretir**, AI aracı üretmez ve görmez.
- Asıl kopya parola yöneticisinde, ikinci kopya çevrimdışı bir yerde durur.
- GitHub'da depo sırrı değil, **`release` ortamının sırrı** olur (`TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). Ortam, sahibin elle onayını ister ve yalnızca korumalı `v*` etiketlerinde açılır.
- PR işleri bu sırra erişemez. Bugünkü CI gibi yalnızca `contents: read` ile çalışır.
- `.env` dosyasına, depoya veya günlüğe yazılmaz. Yalnızca açık anahtar `tauri.conf.json` içindedir.
- **Anahtar değiştirme:** eski anahtarla imzalı bir ara sürüm yeni açık anahtarı taşır. Ara sürümü atlayan kullanıcılar elle kurar.

### 2.4 Yeniden başlatma

Windows'ta eklenti, kurulum başlayınca uygulamayı kendisi kapatır. Klauvie bu yüzden önce:

1. Bekleyen popup'ı kapatır, yeni olay almayı durdurur.
2. Kuyruktaki olayları yazar, limit okuyan yardımcı süreçleri bitirir, SQLite'ı kapatır. Bu, tepsi menüsündeki Çık ile aynı yoldur ve `on_before_exit` içinden çağrılır.
3. Kurulumu başlatır. Yeni sürüm kendiliğinden açılır.

Güncelleme sırasında gelen hook olayları kaybolur: Klauvie kapalıyken `klauvie-hook.exe` olayı saklamadan ve sağlayıcıyı bekletmeden çıkar. Arayüz bunu kurmadan önce söylemeli ve bekleyen bir soru varken kurulumu önermemelidir.

### 2.5 Hatalı güncelleme

| Durum | Sonuç |
| --- | --- |
| İndirme yarıda kaldı | Kurulu sürüm çalışmayı sürdürür. Baştan indirilir |
| İmza geçmedi | Paket silinir, kurulmaz. Ekran bunu açıkça söyler; "yine de kur" yoktur |
| Kurulum yarıda kaldı | Kullanıcı paketi sürümler sayfasından yeniden kurar. Veriler ayrı klasörde olur (2.6) |
| Veritabanı yükseltmesi başarısız | Migration geri alınır, eski şema ve `pre-migration-*.db` kopyası kalır ([STORAGE.md](STORAGE.md)) |
| Yeni sürüm hatalı çıktı | Sürüm `latest.json`'dan çekilir ve **daha büyük numaralı bir düzeltme** yayımlanır |

**Eski sürüme dönüş önerilmez.** Eski Klauvie, yeni şemalı veritabanını `UnsupportedSchema` ile açmaz. Migration kopyaları da otomatik geri yüklenmez, çünkü sonradan silinen kayıtları geri getirebilirler. Bu yüzden çözüm geri dönmek değil, ileri düzeltmektir.

### 2.6 Kullanıcı verileri

- **Çözülmesi gereken çakışma:** Klauvie verilerini `%LOCALAPPDATA%\Klauvie\data` altında tutar. Tauri'nin NSIS paketi `currentUser` modunda varsayılan olarak `%LOCALAPPDATA%\Klauvie` klasörüne kurar ([şablon](https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi)). Program ile özel veriler aynı klasöre düşer ve Klauvie'nin o klasöre koyduğu kısıtlı izinler programı da kapsar. Veriyi taşımak yerine kurulum klasörünün değişmesi önerilir. Bunun için özel NSIS şablonu gerekebilir; denenmedi.
- Paket yalnızca program dosyalarını değiştirir.
- Kaldırma ve güncelleme veri klasörünü silmez. "Verileri de sil" seçeneği yalnızca kaldırmada, kapalı ve açık onaylı olur.
- Hook ayarları, kayıtlı onaylar ve VS Code eklentisi güncellemede kendiliğinden değişmez.

### 2.7 Hook programı ve Klauvie Bridge

**`klauvie-hook.exe`**

- Uygulamanın yanında durur. Hook ayarları onun **tam yolunu** gösterir. Kurulum klasörü güncellemede değişmediği için ayarlar geçerli kalır.
- İlk kurulumda yol değişir: bugünkü `target\release` yolundan kurulum klasörüne. Kullanıcı bir kez **Onar…** der; Codex yeni komutu yeniden inceletir ([HOOK_MANAGEMENT.md](HOOK_MANAGEMENT.md)).
- Program güncelleme anında çalışıyor olabilir ve dosyası kilitlenir. Kurulum öncesi NSIS adımı (`NSIS_HOOK_PREINSTALL`) kısa süre bekleyip yeniden dener. Süreç zaten kısa ömürlüdür.
- Uygulama ve hook her zaman **aynı pakette** gelir. Kilit yüzünden eski hook kalırsa alıcı bir önceki IPC sürümünü de kabul eder (bugün 2 ve 1), daha eskisini reddeder. Bu kural korunmalı ve kurulumdan sonra hook'un sürümü denetlenmelidir. **Bugün böyle bir denetim yok.**

**Klauvie Bridge**

- Kendi sürümü vardır (`BRIDGE_VERSION`). Klauvie eski eklentiyi zaten "güncel değil" gösterir ve yalnızca kullanıcı isterse kurar.
- Uygulama güncellemesi eklentiyi sessizce değiştirmez. Yeni Klauvie, bir önceki eklenti sürümüyle ya çalışmalı ya da açıkça güncelleme istemelidir.
- Eklenti, DE-1 çözülmeden pakete konamaz ([BACKLOG.md](BACKLOG.md)).

### 2.8 Yayın hattı ve maliyet

Bugünkü CI'dan ayrı bir `release.yml` önerilir. Yalnızca `v*` etiketinde ve sahibin onayıyla çalışır:

1. Etiket, masaüstü `Cargo.toml`, `tauri.conf.json` ve `package.json` sürümleri aynı mı? Değilse durur. (Bugün `package.json` 0.0.0, diğerleri 0.1.0.)
2. Testler ve `check:dist` (lisanssız sesleri reddeder).
3. `KLAUVIE_RELEASE_CHANNEL` ile derleme, NSIS paketi ve `.sig` (`bundle.createUpdaterArtifacts`).
4. **Taslak** yayın: paket, imza, `latest.json`, SHA-256 özetleri.
5. Sahip temiz bir Windows'ta dener, sonra yayımlar. Güncelleme ancak o zaman görünür.

**Maliyet:** depo herkese açık olduğu için standart runner'lar ücretsizdir. Depo gizli olursa Windows dakikası [0,010 $](https://docs.github.com/en/billing/reference/actions-runner-pricing) olur; tahminen 15–25 dakikalık bir yayın 0,15–0,25 $ eder. Yayın dosyaları Releases'ta durur, Actions depolama kotasını kullanmaz.

**Kontrol sınırı:** GitHub API'si kimliksiz istekte IP başına saatte 60 yanıt verir. Elle kontrol için yeterlidir. `latest.json` bir yayın dosyasıdır ve bu API'yi kullanmaz.

## 3. Uygulamadan önce gerekenler

Sahibin kararı:

1. Mimarinin onayı: Tauri updater eklentisi ve NSIS `currentUser`. İkisi de yeni bağımlılıktır.
2. İmza anahtarının üretilmesi ve iki yerde saklanması.
3. Deneme kanalı ilk sürümde olacak mı?
4. Kod imzası olmadan yayın yapılacak mı, yoksa SignPath beklenecek mi?
5. Açılışta otomatik kontrol istenecek mi? Öneri: varsayılan kapalı, ayarla açılır. "Varsayılan çevrimdışı" kuralı korunur.

Çözülmesi gereken engeller: [BACKLOG.md §6](BACKLOG.md#6-dağıtım-engelleri) (özellikle DE-1, DE-4 ve DE-6).

Önerilen sıra: kurulum klasörü çakışmasının çözülmesi ve hook'un pakete girmesi → temiz Windows'ta kurma, kaldırma ve üzerine kurma testi → `release.yml` ile taslak → anahtar ve updater → iki deneme sürümü arasında gerçek güncelleme, bozuk imza ve yarıda kesilme testleri → ilk kararlı sürüm.

## 4. Kaynaklar

- [Tauri updater](https://v2.tauri.app/plugin/updater/) · [Windows installer](https://v2.tauri.app/distribute/windows-installer/)
- [GitHub Releases API](https://docs.github.com/en/rest/releases/releases) · [istek sınırları](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api) · [Actions fiyatları](https://docs.github.com/en/billing/reference/actions-runner-pricing)
- [Semantic Versioning 2.0](https://semver.org)

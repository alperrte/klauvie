<p align="center">
  <img src="apps/desktop/src-tauri/icons/app-icon.svg" width="96" alt="Klauvie logosu: dört yapraklı yonca">
</p>

<h1 align="center">Klauvie</h1>

<p align="center"><b>Senin küçük kodlama arkadaşın.</b></p>

<p align="center"><a href="README.md">English</a> · <a href="docs/INSTALLATION.md#windowsta-kurulum">Kurulum</a> · <a href="PRIVACY.md#gizlilik">Gizlilik</a> · <a href="CHANGELOG.md">Değişiklikler</a></p>

Klauvie, VS Code'daki **Claude Code** ve **Codex** sohbetlerini izleyen ücretsiz bir Windows uygulamasıdır. Sohbetlerden biri soru sorduğunda, izin istediğinde veya turunu bitirdiğinde haber verir, konunun ne olduğunu gösterir ve seni doğru sohbete götürür.

Klauvie'nin kaydettiği her şey bilgisayarında kalır. Klauvie hesabı, sunucusu, reklamı veya telemetrisi yoktur. Kodu açık kaynaktır.

<p align="center"><b><a href="https://github.com/alperrte/klauvie/releases/tag/v0.1.0-beta.1">Windows için ilk betayı indir</a></b><br><sub>0.1.0-beta.1 · ücretsiz · 64 bit Windows 11 veya 10</sub></p>

> [!NOTE]
> Bu bir beta sürümüdür ve kurulum paketinin Windows imza sertifikası yoktur, bu yüzden SmartScreen uyarabilir. Dosyayı önce nasıl denetleyeceğin [kurulum rehberinde](docs/INSTALLATION.md#windowsta-kurulum) yazar.

![Oturumlar ekranı: bir sohbet yanıt bekliyor, biri incelemeye hazır, biri hâlâ etkin](docs/images/sessions-tr.png)

<sub>Bu sayfadaki resimler gerçek arayüzü uydurma proje ve sohbetlerle gösterir.</sub>

## Ne yapar?

**Bir sohbet seni beklediğinde haber verir.** Ekranın kenarından küçük bir pencere açılır; onu Klauvie'nin jöle kıvamındaki 3B arkadaşı Vie getirir. Yazı yazarken klavyeyi elinden almaz.

<p align="center"><img src="docs/images/popup-tr.png" width="560" alt="Klauvie bildirimi: bir Claude Code sohbeti soru soruyor"></p>

**Ne sorulduğunu gösterir.** Sorular seçenekleriyle görünür. Claude'un izin istekleri, araç adı ve kısa bir özetle görünür; gizli bilgiye benzeyen kelimeler maskelenir. Yanıtı Claude Code'da veya Codex'te verirsin: Klauvie yalnızca okur, senin yerine soru yanıtlamaz ve izin vermez.

![Bildirimler ekranı: bir soru ve seçenekleri açık](docs/images/notifications-tr.png)

**Seni oraya götürür.** *Oturuma git* doğru VS Code penceresini öne getirir ve sohbeti açar. Bunun için Klauvie ile gelen, isteğe bağlı küçük bir VS Code eklentisi olan Klauvie Bridge kullanılır.

**Plan limitlerini takip eder.** Belgelenmiş bir kaynak varsa limitin ne kadarının kullanıldığını ve ne zaman yenileneceğini gösterir. %75'te, %90'da, limit dolduğunda ve yenilendiğinde haber verir. Bilmediğinde tahmin etmez, bilmediğini söyler.

**İki dil konuşur.** Uygulamanın tamamı Türkçe ve İngilizcedir. Vie'nin iki dilde de kayıtlı, sentetik bir sesi vardır; sesi kısabilir veya kapatabilirsin. Ses kayıtları yalnızca yayımlanan kurulum paketinde bulunur; bu depodan derlenen sürüm sessizdir.

## Neler destekleniyor?

| | VS Code'da Claude Code | VS Code'da Codex |
| --- | --- | --- |
| Tur bitti, incelemeye hazır | Evet | Evet |
| Sorular ve seçenekleri | Evet | Evet |
| İzin istekleri | Evet | Hayır |
| Alt ajanlar ve yarıda kesilen turlar | Evet | Kısmen: alt ajanın bitişi bazen bildirilmiyor |
| Oturuma git | Evet, açık olan sohbetlerde | Evet |
| Plan limitleri | Deneysel: Entegrasyonlar'dan açarsın. VS Code'da da terminalde de çalışır, Claude Code 2.1.287 veya üstünü ister | Evet, bağlantıyı onayladıktan sonra |

- İki aracın da **terminal oturumları** henüz bildirim üretmez.
- "İncelemeye hazır", turun durduğu anlamına gelir. Klauvie görevin başarıyla bittiğini söylemez.
- Klauvie bu iki aracın bildirdiklerine dayanır. Claude Code veya Codex güncellemesi bunu değiştirebilir.

Her satırın kanıtı, sürüm ve tarihleriyle birlikte [sağlayıcı uyumluluğu](docs/PROVIDER_COMPATIBILITY.md) belgesindedir.

## Gerekenler

- 64 bit Windows 10 (1709 veya sonrası) ya da Windows 11. Klauvie yalnızca Windows 11'de denendi.
- Microsoft Edge WebView2. Windows 11'de hazır gelir.
- VS Code'da Claude Code veya Codex.

Yönetici yetkisi gerekmez; Klauvie yönetici olarak başlatılırsa çalışmaz. macOS ve Linux sürümü yoktur.

## Başlarken

1. `Klauvie_0.1.0-beta.1_x64-setup.exe` dosyasını [sürüm sayfasından](https://github.com/alperrte/klauvie/releases/tag/v0.1.0-beta.1) indir ve çalıştır. Kurma, güncelleme ve kaldırma [kurulum rehberinde](docs/INSTALLATION.md#windowsta-kurulum) anlatılır.
2. Klauvie ilk açılışta Claude Code ve Codex'i arar, neyi ekleyeceğini gösterir. Sen onaylamadan hiçbir şey eklemez ve değiştirdiği ayarların yedeğini tutar.
3. Codex, yeni hook'ları kendi penceresinde incelemeni ister. Klauvie bunu senin yerine yapamaz.
4. Bir sohbete mesaj yaz. İlk olay gelince hangi olayların sana haber vereceğini seçersin.

Bunların hepsini atlayabilir, sonra **Ayarlar → Entegrasyonlar** bölümünden yapabilirsin.

**Güncellemeler:** Klauvie yaklaşık günde bir kez GitHub'da yeni sürüm olup olmadığına bakar; bunu kapatabilirsin. Yeni sürümü yalnızca sen tıklayınca indirir ve kurar. Kurulacak paketin projenin imzasını taşıması gerekir.

**Kaldırma:** Windows Ayarları → Uygulamalar bölümünü kullan. Kaldırma sihirbazı Klauvie'nin hook'larını kaldırmak isteyip istemediğini sorar. Sen silmeyi seçmedikçe geçmişin kalır.

## Gizlilik

Klauvie verilerini bilgisayarındaki `%LOCALAPPDATA%\Klauvie` klasöründe tutar: proje klasörleri, oturum adları ve durumları, sana gösterdiği sorular ve izin özetleri. Biten geçmiş 7 gün sonra silinir; istersen bu süre 30 gün olur.

Gönderdiğin mesajları, aldığın yanıtları, kodunu ve terminal çıktısını saklamaz. Bu araçlar bunların bir kısmını Klauvie'nin hook programına verir; program yalnızca belirli alanları iletir. Neyin alındığı, neyin saklandığı ve ağın ne zaman kullanıldığı [PRIVACY.md](PRIVACY.md#gizlilik) belgesinde tek tek yazılıdır.

## Bilinen sınırlar

- Kurulum paketinin Windows kod imzası yoktur.
- Codex izin istekleri ve terminal oturumları kapsam dışıdır (yukarıdaki tabloya bak).
- Klauvie kapalıyken gelen bildirimler kaçar.
- Klauvie Bridge kapatılmış bir Claude sohbetini açamaz.
- Claude plan limitleri deneyseldir ve sen açana kadar kapalıdır. Bir Claude Code güncellemesi bunu durdurabilir; Klauvie'nin geri kalanı çalışmayı sürdürür.

Açık olan her şey [yapılacaklar listesindedir](docs/BACKLOG.md).

## Kaynak koddan derleme

Windows, MSVC derleme araçlarıyla birlikte [Rust](https://rustup.rs) (CI 1.100.1 kullanır) ve Node.js 26 gerekir.

```powershell
cd apps/desktop
npm ci
npm run tauri build -- --no-bundle
```

Uygulama `target\release\klauvie-desktop.exe` dosyasıdır. Hook programı ayrı bir dosyadır ve onun yanında durmalıdır:

```powershell
cargo build --release -p klauvie-hook
```

`npm run installer -- prerelease` ise hook programı ve Klauvie Bridge ile birlikte tam Windows kurulum paketini üretir. Ayrıntılar [geliştirme akışında](docs/DEVELOPMENT_WORKFLOW.md) (İngilizce).

Klauvie bir Rust çalışma alanıdır: Tauri 2 penceresi, React ve TypeScript arayüzü, yerel SQLite veritabanı.

| Klasör | İçinde ne var? |
| --- | --- |
| `crates/` | Alan kuralları, depolama, IPC, hook entegrasyonları ve uygulama katmanı |
| `binaries/klauvie-hook` | Claude Code ve Codex'in başlattığı kısa ömürlü program |
| `apps/desktop` | Pencere, tepsi ve arayüz |
| `apps/vscode-bridge` | Klauvie Bridge |
| `assets/vie` | Vie'nin kaynak dosyaları |

## Geri bildirim ve katkı

Klauvie tek kişinin yaptığı bir beta. Kafanı karıştıran bir şeyi iki cümleyle yazman da hata bildirimi kadar işe yarar. [Bir kayıt aç](https://github.com/alperrte/klauvie/issues/new/choose) ve formu seç: hata, fikir veya beta geri bildirimi. Türkçe yazabilirsin. Deneyenler için adım adım anlatım [beta test rehberinde](docs/BETA-TESTER-GUIDE.md).

Koda katkı için önce [CONTRIBUTING.md](CONTRIBUTING.md) belgesini oku. Güvenlik açığı bulduysan kayıt açmak yerine [SECURITY.md](SECURITY.md) belgesindeki yolu izle (ikisi de İngilizce).

## Lisanslar

| Parça | Lisans |
| --- | --- |
| Kod | [MIT](LICENSE) |
| Vie, logo ve simgeler, Vie'nin sesi | MIT değil. [Varlık lisansı](ASSET_LICENSES.md) bunları Klauvie'nin parçası olarak kullanmana izin verir, başka ürünlerde kullanmana vermez. Ses ElevenLabs ile üretildi; onların [koşullarına](https://elevenlabs.io/terms-of-use) ve [kullanım politikasına](https://elevenlabs.io/use-policy) da tabidir |
| Klauvie'nin içindeki açık kaynak paketler | Kendi lisansları; [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt) dosyasında listelenir |

## Ticari markalar

Klauvie bağımsız bir uygulamadır; Anthropic veya OpenAI ile bağlantılı değildir, onlar tarafından onaylanmaz ve desteklenmez. Claude ve Codex, ilgili sahiplerinin ticari markalarıdır.

> Klauvie is an independent application and is not affiliated with, endorsed by, or sponsored by Anthropic or OpenAI. Claude and Codex are trademarks of their respective owners.

# Installing Klauvie on Windows

[Türkçe](#windowsta-kurulum)

> There is no public release yet. This page describes the installer that is built from this repository.

## What you need

- Windows 10 (version 1709 or later) or Windows 11, 64-bit (x64). The version comes from [Microsoft's list for WebView2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/#supported-windows-versions); Klauvie itself has been tested on Windows 11 only.
- Microsoft Edge WebView2. Windows 11 has it. If it is missing, the installer sets it up, which needs an internet connection.
- 200 MB of free space during the installation. Klauvie takes about 25 MB.
- Claude Code or Codex, if you want something to watch. Both can be added later.

You do not need administrator rights.

## Installing

1. Run `Klauvie_<version>_x64-setup.exe`. It speaks English or Turkish, like your Windows.
2. **Windows may warn you.** The first versions have no code-signing certificate, so SmartScreen can say that the publisher is unknown. Take the file only from this project's releases page and compare its SHA-256 value with the published one:

   ```powershell
   Get-FileHash .\Klauvie_<version>_x64-setup.exe -Algorithm SHA256
   ```

   If the values differ, do not run it. You do not have to change any Windows security setting to install Klauvie.
3. Choose whether you want a desktop shortcut. Klauvie is always in the Start menu.
4. At its first start Klauvie looks for Claude Code and Codex and shows what it would add. **It connects nothing before you agree.** You can skip this and do it later in **Settings → Integrations**.

| What | Where |
| --- | --- |
| Program | `%LOCALAPPDATA%\Programs\Klauvie` |
| Your history, settings and backups | `%LOCALAPPDATA%\Klauvie\data` |
| Browser cache of Klauvie's window | `%LOCALAPPDATA%\app.klauvie.desktop` |
| Hooks, only if you agreed | `settings.json` of Claude Code, `hooks.json` of Codex |

If you choose another folder, it must not contain any of these characters: `' " ! % & | < > ^`, and for Codex also not `$` or a backtick. The hooks start a program in this folder, and such a path cannot be written safely into every shell. Klauvie then refuses to add the hooks. Spaces and letters like `ç` or `ğ` are fine.

## Updating

Klauvie looks for a new version on GitHub about once a day; you can switch that off in **Settings → About**. When there is one, **Update now** downloads it and checks its signature, and **Restart and install** closes Klauvie, installs the new version and opens it again. Nothing is downloaded or installed before you say so. Until the project has a signing key, Klauvie only tells you about new versions.

You can also run the new installer yourself. If Klauvie is open, it asks before it closes it. Your history, settings, hooks and approvals stay, and your Claude Code and Codex sessions keep running. Notifications that arrive while Klauvie is closed are missed.

An older version is not installed over a newer one, because it might not be able to open the newer data.

## If you used Klauvie from the source code before

Hooks contain the full path of `klauvie-hook.exe`. After the installation they still point to your development folder. Klauvie never changes them on its own. In **Settings → Integrations**, choose **Check connection** and then **Repair…**: the old entries are replaced, not doubled, and a backup is kept. Do this before you delete the development folder. Codex asks you to review the hooks again, because their command has changed.

Klauvie from the source code and the installed one use the same data folder and cannot run at the same time.

## Uninstalling

Use **Windows Settings → Apps → Klauvie**.

- **Hooks:** the uninstaller asks whether to remove Klauvie's hooks, its status line and its plugin for Claude usage limits. Say yes, unless you are about to install Klauvie again. Only entries that start this installation are removed. Hooks of other tools stay, and a status line you had before comes back.
- **Your data stays**, so a later installation finds it again. To delete it, tick **Also delete my history, settings and backups** and confirm once more. Files in the data folder that are not Klauvie's are left alone.
- **Klauvie Bridge** stays in VS Code. Remove it in the Extensions view.
- Copies named `.klauvie-backup-*` stay next to the settings Klauvie changed. They hold those settings as they were before. Delete them if you do not need them.

The uninstaller tells you about everything it could not remove.

## Without questions

| Command | What it does |
| --- | --- |
| `Klauvie_…-setup.exe /S` | Installs silently, with a desktop shortcut |
| `Klauvie_…-setup.exe /S /NS` | Installs silently, without any new shortcut |
| `uninstall.exe /S` | Uninstalls silently. Klauvie's hooks are removed, your data stays |
| `uninstall.exe /S /DELETEAPPDATA` | The same, and deletes your data |

A silent installation that cannot be carried out ends with exit code 2.

---

# Windows'ta kurulum

> Henüz herkese açık bir sürüm yok. Bu sayfa, bu depodan üretilen kurulum paketini anlatır.

## Gerekenler

- 64 bit (x64) Windows 10 (1709 veya sonrası) ya da Windows 11. Sürüm sınırı [Microsoft'un WebView2 listesinden](https://learn.microsoft.com/en-us/microsoft-edge/webview2/#supported-windows-versions) gelir; Klauvie yalnızca Windows 11'de denendi.
- Microsoft Edge WebView2. Windows 11'de hazır gelir. Eksikse kurulum onu da kurar, bunun için internet gerekir.
- Kurulum sırasında 200 MB boş alan. Klauvie yaklaşık 25 MB yer kaplar.
- İzlemek için Claude Code veya Codex. Sonradan da eklenebilir.

Yönetici izni gerekmez.

## Kurma

1. `Klauvie_<sürüm>_x64-setup.exe` dosyasını çalıştır. Windows'unun diline göre Türkçe veya İngilizce açılır.
2. **Windows uyarı gösterebilir.** İlk sürümlerin kod imzalama sertifikası yok, bu yüzden SmartScreen yayıncının bilinmediğini söyleyebilir. Dosyayı yalnızca bu projenin sürümler sayfasından al ve SHA-256 değerini yayımlanan değerle karşılaştır:

   ```powershell
   Get-FileHash .\Klauvie_<sürüm>_x64-setup.exe -Algorithm SHA256
   ```

   Değerler farklıysa çalıştırma. Klauvie'yi kurmak için hiçbir Windows güvenlik ayarını değiştirmen gerekmez.
3. Masaüstü kısayolu isteyip istemediğini seç. Klauvie her durumda Başlat menüsündedir.
4. Klauvie ilk açılışta Claude Code ve Codex'i arar, ne ekleyeceğini gösterir. **Sen onaylamadan hiçbir bağlantı kurmaz.** Bu adımı atlayıp sonra **Ayarlar → Entegrasyonlar** ekranından yapabilirsin.

| Ne | Nerede |
| --- | --- |
| Program | `%LOCALAPPDATA%\Programs\Klauvie` |
| Geçmişin, ayarların ve yedeklerin | `%LOCALAPPDATA%\Klauvie\data` |
| Klauvie penceresinin tarayıcı önbelleği | `%LOCALAPPDATA%\app.klauvie.desktop` |
| Yalnızca onayladıysan hook'lar | Claude Code için `settings.json`, Codex için `hooks.json` |

Başka bir klasör seçersen yolunda şu karakterler olmamalı: `' " ! % & | < > ^`, Codex için ayrıca `$` ve ters tırnak. Hook'lar bu klasördeki bir programı başlatır ve böyle bir yol her kabukta güvenle yazılamaz. Klauvie bu durumda hook eklemeyi reddeder. Boşluk ve `ç`, `ğ` gibi harfler sorun çıkarmaz.

## Güncelleme

Klauvie yaklaşık günde bir kez GitHub'da yeni sürüm arar; bunu **Ayarlar → Hakkında** ekranından kapatabilirsin. Yeni sürüm varsa **Şimdi güncelle** paketi indirir ve imzasını doğrular, **Yeniden başlat ve kur** Klauvie'yi kapatır, yeni sürümü kurar ve yeniden açar. Sen istemeden hiçbir şey indirilmez veya kurulmaz. Projenin imza anahtarı hazır olana kadar Klauvie yeni sürümü yalnızca haber verir.

Yeni paketi kendin de çalıştırabilirsin. Klauvie açıksa kapatmadan önce sorar. Geçmişin, ayarların, hook'ların ve onayların kalır; Claude Code ve Codex oturumların çalışmaya devam eder. Klauvie kapalıyken gelen bildirimler kaçırılır.

Yeni bir sürümün üzerine eskisi kurulmaz, çünkü eskisi yeni verileri açamayabilir.

## Klauvie'yi daha önce kaynak koddan kullandıysan

Hook'lar `klauvie-hook.exe` dosyasının tam yolunu içerir. Kurulumdan sonra hâlâ geliştirme klasörünü gösterirler. Klauvie bunları kendiliğinden değiştirmez. **Ayarlar → Entegrasyonlar** ekranında önce **Bağlantıyı kontrol et**, sonra **Onar…** de: eski kayıtlar çoğaltılmaz, yenileriyle değiştirilir ve yedek alınır. Bunu geliştirme klasörünü silmeden önce yap. Komut değiştiği için Codex hook'ları yeniden incelemeni ister.

Kaynak koddan çalışan Klauvie ile kurulu olan aynı veri klasörünü kullanır ve aynı anda çalışamaz.

## Kaldırma

**Windows Ayarları → Uygulamalar → Klauvie** yolunu kullan.

- **Hook'lar:** kaldırma sihirbazı Klauvie'nin hook'larını, durum satırını ve Claude kullanım limitleri eklentisini kaldırmak isteyip istemediğini sorar. Hemen yeniden kurmayacaksan Evet de. Yalnızca bu kurulumu çalıştıran kayıtlar kaldırılır. Diğer araçların hook'ları kalır, önceki durum satırın geri gelir.
- **Verilerin kalır**, sonraki kurulum onları yeniden bulur. Silmek için **Geçmişimi, ayarlarımı ve yedeklerimi de sil** kutusunu işaretle ve bir kez daha onayla. Veri klasöründeki, Klauvie'ye ait olmayan dosyalara dokunulmaz.
- **Klauvie Bridge** VS Code'da kalır. Uzantılar görünümünden kaldır.
- `.klauvie-backup-*` adlı kopyalar, Klauvie'nin değiştirdiği ayarların yanında kalır. O ayarların önceki halini içerirler. İhtiyacın yoksa sil.

Kaldırma sihirbazı silemediği her şeyi söyler.

## Soru sormadan kurma

| Komut | Ne yapar |
| --- | --- |
| `Klauvie_…-setup.exe /S` | Sessiz kurar, masaüstü kısayolu da ekler |
| `Klauvie_…-setup.exe /S /NS` | Sessiz kurar, yeni kısayol eklemez |
| `uninstall.exe /S` | Sessiz kaldırır. Klauvie'nin hook'ları silinir, verilerin kalır |
| `uninstall.exe /S /DELETEAPPDATA` | Aynısını yapar, verilerini de siler |

Yapılamayan sessiz kurulum 2 çıkış koduyla biter.

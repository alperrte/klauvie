# Privacy

[Türkçe](#gizlilik)

This page describes what Klauvie does, checked against its code on 26 December 2026. It covers the version you can download and builds from this repository. Differences in a personal build are marked.

**In short**

- Klauvie has no server, no account and no telemetry. The project receives nothing about you or your work.
- What it records stays in your Windows user folder. Finished history is deleted after 7 days by default.
- Claude Code and Codex hand Klauvie's hook program more than Klauvie needs. The program passes on a fixed list of fields and drops the rest.
- Klauvie itself uses the network for one thing: looking for a new version on GitHub, and downloading it if you ask for it.

## What Klauvie receives

Nothing is received until you agree to add Klauvie's hooks to Claude Code or Codex. From then on, the tool starts `klauvie-hook.exe` for certain events and gives it a block of data. **That block can contain your message, the input of a tool or the last answer.** The program reads it in memory and forwards only this:

| Field | Example |
| --- | --- |
| Which tool, which event and when | Codex, turn stopped |
| Session and turn identifiers | An opaque number from the tool |
| The project folder | `C:\Projects\weather-app` |
| A question to you | Up to four questions with title, text and options |
| A Claude permission request | Tool name, kind of operation, program name, file name without its folder, and Claude's own short description |
| Subagents and background tasks | An identifier, a type name and whether they are running |
| Whether Claude's last message ends with a question | Yes or no. Checked only while Claude pauses with background work still running; the program looks for a question mark and passes on nothing of the text |

Words that look like passwords or keys are replaced with `•••` in questions and descriptions. This is a safety net that works by pattern; it cannot recognise every secret.

The forwarding uses a local Windows channel that only your own logon session can open. If Klauvie is closed, the event is dropped.

### With your approval

| Source | What is read | What is not kept |
| --- | --- | --- |
| **Codex plan limits and chat names.** Klauvie briefly starts the `codex.exe` that came with your Codex extension and asks it for the account, its limits and the names of chats | Percent used, renewal time, chat names | The answer also contains your e-mail address and the first words of a chat. Klauvie discards both while reading. It keeps a one-way code to tell two accounts apart |
| **Plugin for Claude usage limits** (optional, experimental). Klauvie adds a small plugin to Claude Code. After an answer, Claude Code gives it the limits of your plan | Percent used and renewal time of the 5-hour and the weekly limit, with the session identifier | The plugin does not read the chat and sends no request to Claude |
| **Claude status line** (optional, terminal sessions) | Session identifier and name, percent used and renewal time | Everything else in the status line data |
| **Klauvie Bridge** (optional VS Code extension) | Which project folders are open in which VS Code window, the names and identifiers of open Claude chats (from `claude agents --json`), and the identifiers of open Codex tabs | Chat contents are not read |

A chat name is chosen by Claude or Codex and often says what the chat is about.

Klauvie does not read your Claude or OpenAI login, tokens or cookies. The programs it starts use your login themselves, as they always do.

*Personal build only:* a build made with `npm run build:personal` can also ask `claude.exe` for Claude's limits. The version you download does not contain this.

## What Klauvie stores

Everything is in your Windows user folder. It is not encrypted by Klauvie; the data folder is restricted to your Windows user.

| Where | What |
| --- | --- |
| `%LOCALAPPDATA%\Klauvie\data` | The database: sessions (folder, name, state, times), events (kind and time), notifications with the question or permission summary, subagent types, limit percentages, your approvals and settings |
| the same folder | Backups of the database |
| `%LOCALAPPDATA%\Klauvie\bridge` | Small files that Klauvie and Klauvie Bridge exchange |
| `%LOCALAPPDATA%\app.klauvie.desktop` | The window's own storage: language, choices for Vie, the time of the last version check |
| Windows Credential Manager | A random key for the local channel. It is valid until you sign out and is removed when Klauvie closes |
| Next to the settings of Claude Code and Codex | Copies named `.klauvie-backup-*`, made before Klauvie changed those settings |

Klauvie does not store your messages, the answers, your source code, full command lines, terminal output, the content of files or environment variables. A question or a description can of course quote a piece of them.

It writes no log file.

## How long it stays

- **History:** 7 days, or 30 if you choose so in **Settings → Privacy and data**. Klauvie cleans up at start and about once a day.
- **Notifications you have not dismissed** stay longer, together with their session, so that a waiting question does not disappear.
- **Approvals, limits and settings** stay until you change or delete them.
- **Backups:** about one a day, at most three, none older than three days. They are deleted before old history is, so that deleted records do not live on in them.
- **Copies made before a database upgrade** (`pre-migration-*.db`) are kept for safety and are not cleaned up by age.

### Deleting

| What you do | What goes |
| --- | --- |
| Delete a notification or a session, or clear the history | Those records and the daily backups, permanently |
| Remove a connection in **Settings → Integrations** | Klauvie's hooks and its approval for that tool |
| Uninstall and tick **Also delete my history, settings and backups** | The database, all backups and the window's storage |
| Uninstall without it | Only the program. Your data stays for a later installation |

The `.klauvie-backup-*` copies are not removed by any of these, because they are copies of your own settings. Delete them by hand. Klauvie Bridge is removed in VS Code.

Deleted files can sometimes be recovered with special tools, as with any program.

## When the network is used

| What | When | What is sent |
| --- | --- | --- |
| Version check | Shortly after start and at most once in 24 hours, or when you press the button. You can switch the automatic check off in **Settings → About** | A request to `api.github.com` with the name `Klauvie`. No version, identifier or usage data. GitHub sees your IP address, as with any visit |
| Update download | Only after you click **Update now** | A request for the package to GitHub |
| Links in the app | When you click one | Your browser opens the page |

Other programs have their own connections: `codex.exe` asks OpenAI for your limits when Klauvie starts it, and Claude Code and Codex talk to their services as usual. Klauvie's window is drawn by Microsoft Edge WebView2, a part of Windows with its own [privacy information](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/data-privacy). GitHub's handling of requests is described in [its privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

**Sounds** are files inside the app. Klauvie does not contact a speech service.

## Limits of this protection

Another program that runs under your Windows user can read the same files you can, including Klauvie's. An administrator can too. Klauvie cannot protect against either.

## Questions

Open an issue on GitHub, without personal data in it. For vulnerabilities see [SECURITY.md](SECURITY.md).

---

# Gizlilik

[English](#privacy)

Bu sayfa Klauvie'nin ne yaptığını anlatır ve 26 Aralık 2026'da kodla karşılaştırılmıştır. İndirilebilecek sürümü ve bu depodan yapılan derlemeleri kapsar. Kişisel derlemedeki farklar ayrıca yazılıdır.

**Kısaca**

- Klauvie'nin sunucusu, hesabı ve telemetrisi yoktur. Projeye sen veya işin hakkında hiçbir şey ulaşmaz.
- Kaydettikleri Windows kullanıcı klasöründe kalır. Biten geçmiş, varsayılan olarak 7 gün sonra silinir.
- Claude Code ve Codex, Klauvie'nin hook programına gerekenden fazlasını verir. Program yalnızca belirli alanları iletir, kalanını atar.
- Klauvie'nin kendisi ağı tek bir iş için kullanır: GitHub'da yeni sürüm olup olmadığına bakmak ve sen istersen indirmek.

## Klauvie ne alır?

Klauvie'nin hook'larını Claude Code'a veya Codex'e eklemeyi onaylayana kadar hiçbir şey almaz. Onayından sonra bu araç belirli olaylarda `klauvie-hook.exe` programını başlatır ve ona bir veri bloğu verir. **Bu blokta mesajın, bir aracın girdisi veya son yanıt bulunabilir.** Program bloğu bellekte okur ve yalnızca şunları iletir:

| Alan | Örnek |
| --- | --- |
| Hangi araç, hangi olay, ne zaman | Codex, tur durdu |
| Oturum ve tur kimlikleri | Aracın verdiği, anlam taşımayan bir numara |
| Proje klasörü | `C:\Projeler\weather-app` |
| Sana sorulan soru | En çok dört soru: başlık, metin ve seçenekler |
| Claude'un izin isteği | Araç adı, işlem türü, program adı, klasörü olmadan dosya adı ve Claude'un kendi kısa açıklaması |
| Alt ajanlar ve arka plan görevleri | Kimlik, tür adı ve çalışıp çalışmadığı |
| Claude'un son mesajının soruyla bitip bitmediği | Evet ya da hayır. Yalnızca Claude, arka planda iş sürerken durduğunda bakılır. Program soru işareti arar; metinden hiçbir şey iletmez |

Sorularda ve açıklamalarda parolaya veya anahtara benzeyen kelimeler `•••` ile değiştirilir. Bu, kalıba bakan ek bir önlemdir; her gizli bilgiyi tanıyamaz.

İletim, yalnızca senin Windows oturumunun açabildiği yerel bir kanaldan yapılır. Klauvie kapalıysa olay atılır.

### Senin onayınla

| Kaynak | Okunan | Saklanmayan |
| --- | --- | --- |
| **Codex plan limitleri ve sohbet adları.** Klauvie, Codex eklentinle gelen `codex.exe` programını kısa süre başlatır; hesabı, limitlerini ve sohbet adlarını sorar | Kullanım yüzdesi, yenilenme zamanı, sohbet adları | Yanıtta e-posta adresin ve sohbetin ilk sözleri de bulunur. Klauvie ikisini de okurken atar. İki hesabı ayırt etmek için geri çevrilemeyen bir kod tutar |
| **Claude kullanım limitleri eklentisi** (isteğe bağlı, deneysel). Klauvie, Claude Code'a küçük bir eklenti ekler. Claude Code bir yanıttan sonra ona planının limitlerini verir | 5 saatlik ve haftalık limitin kullanım yüzdesi ile yenilenme zamanı, yanında oturum kimliği | Eklenti sohbeti okumaz ve Claude'a istek göndermez |
| **Claude durum satırı** (isteğe bağlı, terminal oturumları) | Oturum kimliği ve adı, kullanım yüzdesi, yenilenme zamanı | Durum satırı verisinin geri kalanı |
| **Klauvie Bridge** (isteğe bağlı VS Code eklentisi) | Hangi VS Code penceresinde hangi proje klasörlerinin açık olduğu, açık Claude sohbetlerinin adları ve kimlikleri (`claude agents --json` komutundan), açık Codex sekmelerinin kimlikleri | Sohbetlerin içeriği okunmaz |

Sohbet adını Claude veya Codex koyar; ad çoğu zaman sohbetin konusunu söyler.

Klauvie, Claude veya OpenAI girişini, jetonlarını ve çerezlerini okumaz. Başlattığı programlar girişini her zamanki gibi kendileri kullanır.

*Yalnızca kişisel derleme:* `npm run build:personal` ile yapılan derleme, Claude'un limitlerini `claude.exe` programına da sorabilir. İndirilecek sürümde bu yoktur.

## Klauvie ne saklar?

Her şey Windows kullanıcı klasöründedir. Klauvie bunları şifrelemez; veri klasörünü yalnızca senin Windows kullanıcın açabilir.

| Yer | İçerik |
| --- | --- |
| `%LOCALAPPDATA%\Klauvie\data` | Veritabanı: oturumlar (klasör, ad, durum, zaman), olaylar (tür ve zaman), soru veya izin özetiyle bildirimler, alt ajan türleri, limit yüzdeleri, onayların ve ayarların |
| aynı klasör | Veritabanının yedekleri |
| `%LOCALAPPDATA%\Klauvie\bridge` | Klauvie ile Klauvie Bridge'in birbirine bıraktığı küçük dosyalar |
| `%LOCALAPPDATA%\app.klauvie.desktop` | Pencerenin kendi deposu: dil, Vie ile ilgili seçimler, son sürüm denetiminin zamanı |
| Windows Kimlik Bilgisi Yöneticisi | Yerel kanal için rastgele bir anahtar. Windows oturumunu kapatana kadar geçerlidir, Klauvie kapanınca silinir |
| Claude Code ve Codex ayarlarının yanı | Klauvie o ayarları değiştirmeden önce alınan `.klauvie-backup-*` adlı kopyalar |

Klauvie mesajlarını, yanıtları, kaynak kodunu, tam komut satırlarını, terminal çıktısını, dosya içeriklerini ve ortam değişkenlerini saklamaz. Yine de bir soru veya açıklama bunlardan bir parça alıntılayabilir.

Günlük (log) dosyası yazmaz.

## Ne kadar kalır?

- **Geçmiş:** 7 gün. **Ayarlar → Gizlilik ve veri** bölümünden 30 gün seçebilirsin. Klauvie açılışta ve yaklaşık günde bir temizlik yapar.
- **Kapatmadığın bildirimler**, oturumlarıyla birlikte daha uzun kalır; böylece bekleyen bir soru kaybolmaz.
- **Onaylar, limitler ve ayarlar** sen değiştirene veya silene kadar kalır.
- **Yedekler:** yaklaşık günde bir, en çok üç tane, en eskisi üç günlük. Eski geçmiş silinmeden önce yedekler silinir; böylece silinen kayıtlar yedekte yaşamaz.
- **Veritabanı yükseltilmeden önce alınan kopyalar** (`pre-migration-*.db`) güvenlik için tutulur ve yaşına göre silinmez.

### Silme

| Yaptığın | Silinen |
| --- | --- |
| Bir bildirimi veya oturumu silmek, geçmişi temizlemek | O kayıtlar ve günlük yedekler, kalıcı olarak |
| **Ayarlar → Entegrasyonlar** bölümünde bağlantıyı kaldırmak | Klauvie'nin hook'ları ve o araç için onayı |
| Kaldırırken **Geçmişimi, ayarlarımı ve yedeklerimi de sil** seçeneğini işaretlemek | Veritabanı, bütün yedekler ve pencerenin deposu |
| İşaretlemeden kaldırmak | Yalnızca program. Verin sonraki kurulum için kalır |

`.klauvie-backup-*` kopyaları bunların hiçbiriyle silinmez, çünkü senin kendi ayarlarının kopyasıdır. Onları elle silebilirsin. Klauvie Bridge, VS Code içinden kaldırılır.

Her programda olduğu gibi, silinen dosyalar bazen özel araçlarla geri getirilebilir.

## Ağ ne zaman kullanılır?

| Ne | Ne zaman | Ne gönderilir |
| --- | --- | --- |
| Sürüm denetimi | Açılıştan kısa süre sonra ve 24 saatte en çok bir kez ya da düğmeye bastığında. Otomatik denetimi **Ayarlar → Hakkında** bölümünden kapatabilirsin | `api.github.com` adresine `Klauvie` adıyla bir istek. Sürüm, kimlik veya kullanım verisi gönderilmez. GitHub, her ziyarette olduğu gibi IP adresini görür |
| Güncelleme indirme | Yalnızca **Şimdi güncelle** düğmesine bastıktan sonra | GitHub'a paket isteği |
| Uygulamadaki bağlantılar | Tıkladığında | Sayfayı tarayıcın açar |

Diğer programların kendi bağlantıları vardır: `codex.exe`, Klauvie onu başlattığında limitlerini OpenAI'ye sorar; Claude Code ve Codex kendi servisleriyle her zamanki gibi konuşur. Klauvie'nin penceresini Windows'un bir parçası olan Microsoft Edge WebView2 çizer; onun ayrı bir [gizlilik açıklaması](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/data-privacy) vardır. GitHub'ın istekleri nasıl işlediği [kendi gizlilik bildiriminde](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement) yazar.

**Sesler** uygulamanın içindeki dosyalardır. Klauvie bir konuşma servisine bağlanmaz.

## Bu korumanın sınırları

Senin Windows kullanıcınla çalışan başka bir program, Klauvie'ninkiler dahil, senin okuyabildiğin dosyaları okuyabilir. Yönetici de okuyabilir. Klauvie ikisine karşı da koruyamaz.

## Sorular

GitHub'da, içine kişisel bilgi yazmadan bir sorun kaydı aç. Güvenlik açıkları için [SECURITY.md](SECURITY.md) belgesine bak (İngilizce).

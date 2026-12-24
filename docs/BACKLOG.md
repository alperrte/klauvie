# Backlog

Klauvie'nin açık işlerinin tek listesi. Son güncelleme: 25 Aralık 2026 (KL-016).

- Buradaki bir madde onaylanmış iş sayılmaz. Sıraya proje sahibi alır.
- "Kanıt" ölçülen veya okunan şeydir. "Çıkarım" yazıyorsa kanıtlanmamıştır.
- Biten madde silinir, sonucu ilgili belgeye yazılır.

## 1. Codex alt ajan takibi (sahip kararıyla ertelendi)

Kod, testler ve sözleşmedeki yetenek duruyor. Yeni geliştirme ve canlı test yapılmıyor.

| No | Konu | Bilinen | Kalan iş |
| --- | --- | --- | --- |
| CX-1 | Kaybolan `SubagentStop` | 23 Aralık 2026, 14:57 turunda iki bitişten biri (14:59:13) Klauvie'ye ulaşmadı. Codex o bitişte 2,02 saniye bekledi; bu, hook'un o günkü 2 saniyelik sınırıydı. Nedenin zaman aşımı olduğu çıkarımdır, Codex bunu ayrıca kaydetmiyor | Yeni sınırla aynı senaryoyu tekrarlamak |
| CX-2 | Zaman aşımı değişikliği | Codex hook sınırı 2 saniyeden 10 saniyeye çıkarıldı (`0fe0991`). Canlı doğrulanmadı | Entegrasyonlar ekranında Codex için "Süreyi yenile…", ardından Codex'te hook güveni ve Klauvie'de onay. Kurulu hook'lar o zamana kadar eski sınırla çalışır |
| CX-3 | Kayıp bitişin etkisi | Bitişi gelmeyen alt ajan açık kalır ve ana oturumun "incelemeye hazır" bildirimini `SessionEnd` gelene kadar tutar. Ekran 30 dakika sessizlikten sonra "sessiz" gösterir, tamamlandı demez | Codex'ten çalışan iş listesi gibi güvenilir ikinci bir kaynak bulunursa kural eklemek. Süreye bakıp tamamlandı saymak kabul edilmez |
| CX-4 | Eksik canlı doğrulama | Olaylar canlı geldi. Alt ajanın ekranda açılıp kapanması, kesilen turda ve yeniden başlatmada davranışı canlı görülmedi | Sahip Codex işine döndüğünde |

## 2. Canlı doğrulama bekleyenler

| No | Konu | Durum |
| --- | --- | --- |
| LV-1 | `Interrupt` (Durduruldu durumu) | Proje sahibi 23 Aralık 2026'da ekranda denediğini ve kabul ettiğini bildirdi. Kapanıştaki kayıtlar bunu göstermiyor: saklanan onaylarda `Interrupt` yok (Claude sözleşme 3, Codex sözleşme 2) ve son kesinti olayı 16:20'de, onaysız geldi. Onay Klauvie'de "Onayı güncelle…" ile verilince bir kesintinin kaydı görülmeli |
| LV-2 | `Interrupt` ve tur kimliği | Olayın durdurulan turun kimliğini her zaman taşıdığı kanıtlanmadı. Kimlik yoksa veya eşleşmiyorsa bekleme kapatılmaz |
| LV-3 | Codex `PermissionRequest` | Sözleşmede kapalı. Codex soruları VS Code panelinde açık |
| LV-4 | Terminal (CLI) oturumları | Hiçbir yetenek doğrulanmadı, sözleşme CLI'ye izin vermiyor |
| LV-5 | Claude statusLine limitleri | Yalnızca terminal oturumlarında çalışır. Gerçek bir terminal oturumuyla denenmedi |
| LV-6 | Codex `SessionEnd` | Hook olayı ilk kez canlı geldi (23 Aralık 2026 18:13:20). `Subagents` onayı olmadığı için duruma etkisi olmadı; onaylı etkisi denenmedi |
| LV-7 | `StopFailure` ve gerçek limit dolması | Yalnızca örnek veriyle test edildi |
| LV-8 | İçerik çıkarımı | Soru ve izin metinleri gerçek yüklerle tek tek karşılaştırılmadı |
| LV-9 | Donanım ve süre | Düşük güçlü bilgisayar, farklı DPI'li çoklu monitör ve günler süren çalışma ölçülmedi |
| LV-11 | Popup'ın erken kapanması | Bir kez, testler bilgisayarı tam yüklerken, popup 8 yerine yaklaşık 4,3 sn sonra kapandı. İki tekrarda olmadı, nedeni bulunmadı |

## 3. Oturum durumu

- **OD-1. "Durduruldu" ve "Hazır" yeni istemle hemen kalkmaz.** Durumu yalnızca doğrulanmış olaylar değiştirir. Yeni istemden sonra ilk dosya yazma, izin, soru veya bitiş olayına kadar eski durum görünür.
- **OD-2. Claude izni turun ortasında kapanmaz.** İzin verildikten sonra bekleme, turun `Stop` olayına kadar kalır. Hook belgelerinde iznin yanıtlandığını bildiren bir olay yok; `PermissionRequest` araç çağrısının kimliğini de taşımaz, bu yüzden sonraki bir araç olayı hangi izne ait olduğunu kanıtlamaz. Claude **soruları** KL-016 ile yanıtlandığı anda kapanır (`PostToolUse(AskUserQuestion)`). Şunlar turun sonuna kadar bekler: aynı bekleyişte ikinci bir istek geldiyse, önce açık kalmış bir izin varsa ve Codex soruları (aracı yanıtı beklemeden tamamlanır).
- **OD-3. Kesinti olayı diske hemen yazılmaz.** Kuyruktayken uygulama kapanırsa "Durduruldu" kaybolabilir; oturum yeniden açılışta "son bilinen" olarak görünür.
- **OD-4. Migration 005 öncesi takılı satırlar.** Tur kimliği olmayan eski bekleme satırları kendiliğinden kapanmaz. Tahminle kapatılmaz; aday çözüm ayrı onay ister.
- **OD-5. Geçmiş listeleri.** Çözülmüş bir soru, geçmişte hâlâ bekliyormuş gibi okunmamalı. Masa ve çekmece düzeltildi, diğer yüzeyler gözden geçirilmeli.
- **OD-6. "Son bilinen" oturumların masadaki notlarında güncellik uyarısı eksik.**
- **OD-7. Kapanan "Hazır" oturum geçmişten silinemez.** `SessionEnd` hazır durumunu korur, silme ise yalnızca bitmiş veya durumu bilinmeyen oturumları kabul eder. Böyle bir oturum gizlenebilir. Silme isteği hata vermeden "0 kayıt" döndürür. Kuralın değişip değişmeyeceği sahip kararıdır.

## 4. Kullanım limitleri

- **UL-1. Claude `get_usage` deneysel.** VS Code paneliyle uyumlu, terminal açmayan ve ücret üretmeyen resmi kaynak olarak yalnızca bu bulundu ([Agent SDK başvurusu](https://code.claude.com/docs/en/agent-sdk/typescript)). SDK bu yöntemi "değişebilir, güvenmeyin" diye işaretliyor. Yanıt değişirse Klauvie yüzde göstermez, nedenini yazar. Her Claude Code büyük sürümünde yeniden denenmeli.
- **UL-2. Panelde statusLine.** [Resmi belge](https://code.claude.com/docs/en/statusline) limit alanlarını anlatıyor ama VS Code panelinde çalıştığını söylemiyor. Belgelenirse `get_usage` yerine tercih edilir.
- **UL-3. "Limitin yenilendi" bildirimi kaçabilir.** Sağlayıcı, sıfırlanma saati geçmiş bir pencereyi yeni dönemden önce bir kez daha bildirirse Klauvie bu pencereyi geçersiz sayar ve saklanan kaydı siler (`UsageWindow::new`, `record_usage`). Sonraki okuma karşılaştırılacak bir dönem bulamaz, bildirim ve ses gelmez. Yanlış bir bildirim oluşmaz, yalnızca doğrusu kaçar. KL-016E'de Codex'in yerine geçen test sunucusuyla görüldü; gerçek sağlayıcının böyle bir yanıt verdiği görülmedi.

## 5. Oturuma Git

- **OG-1. Codex için belgelenmiş bir bağlantı yok.** Kullanılan yol eklentinin güncellemesiyle bozulabilir. Bozulursa Klauvie sohbet açmaz ve nedenini söyler.
- **OG-2. Yalnızca pencerenin ilk klasörü aranır.** Çok klasörlü bir çalışma alanında ikinci klasördeki Claude sohbeti bulunmayabilir. Yanlış sohbet açılmaz.
- **OG-3. VS Code'un izin sorusu görünmüyor.** VS Code bir eklentinin bağlantısını ilk açışta sorarsa Klauvie bunu ancak süre dolunca, genel bir ipucuyla söyleyebilir. VS Code bu soruyu eklentilere bildirmez.

## 6. Dağıtım engelleri

Aşağıdakiler çözülmeden Klauvie veya VS Code eklentisi dağıtılmaz. Bu bölüm hukuki görüş değildir.

| No | Engel | Resmi kaynak ne diyor | Gereken |
| --- | --- | --- | --- |
| DE-1 | Klauvie Bridge, `@anthropic-ai/claude-agent-sdk` paketini içerir | Paket "All rights reserved" lisanslıdır ve Anthropic'in [hukuki sözleşmelerine](https://code.claude.com/docs/en/legal-and-compliance) bağlıdır. SDK, son kullanıcıya sunulan ürünlerde de Ticari Şartlara tabidir ([SDK genel bakış](https://code.claude.com/docs/en/agent-sdk/overview)). MIT lisansı bu paketi kapsamaz | Anthropic'ten yazılı yanıt ya da başlık okumayı SDK'sız, belgelenmiş bir yolla yapmak |
| DE-2 | Klauvie, limitleri okumak için kullanıcının kendi `claude.exe` programını başlatır | Üçüncü taraf ürünler, önceden onay olmadan claude.ai girişi veya limitleri sunamaz; kullanıcı adına plan kimliğiyle istek yönlendiremez. Klauvie kimlik bilgisi okumaz ve model isteği göndermez, ancak bu kullanımın izinli olduğu açıkça yazmıyor | Anthropic'ten yazılı yanıt. O zamana kadar yalnızca kişisel, yerel kullanım; özellik varsayılan olarak kapalı |
| DE-3 | Ad ve görünüm | Ürünler "Claude Code" adını taşıyamaz ve Claude Code gibi görünemez | Yayından önce ad, metin ve mağaza açıklamalarını kontrol etmek |
| DE-4 | Vie'nin sesi | 32 yeni ElevenLabs kaydının (KL-016) dağıtım hakkı doğrulanmadı. Kayıtlar Git dışındadır ve `check:dist` bu kayıtlarla bilerek başarısız olur. Eski kayıtlar yerel `backup/feat-vie-companion-before-voice-cleanup` dalının geçmişinde duruyor | Proje sahibinin üretim tarihindeki planı, modeli ve sesin koşullarını doğrulaması; kayıtların herkese açık depoda mı yalnızca pakette mi duracağının netleşmesi ([AUDIO.md](../assets/vie/audio/AUDIO.md)). Yedek dal hiçbir zaman push edilmez |
| DE-5 | Geçici varlıklar | `assets/provisional/` içindeki Vie kırpmaları, yonca ve harf rozetleri yayın varlığı değildir | Son varlıklar |
| DE-6 | İmza ve kurulum | İmzalı kurulum paketi yok. `tauri.conf.json` paketlemeyi kapalı tutar ve `klauvie-hook.exe` dosyasını içermez; hook'lar bu dosyayı uygulamanın yanında arar | Yayın aşaması. Kurulum paketi `klauvie-hook.exe` dosyasını uygulamanın yanına koymalı. Kurulum klasörü, veri klasörü `%LOCALAPPDATA%\Klauvie` ile çakışmamalı. Mimari önerisi: [UPDATES.md](UPDATES.md) |

## 7. Teknik borç

- **TB-1.** `finish_batch` geri çekme yolu deterministik bir testle sınanmadı.
- **TB-2.** `Storage::upsert_panel_trust` ve `delete_panel_trust` crate dışına açık. `klauvie-app`'in SQLite'a doğrudan erişmediği bir testle korunmalı.
- **TB-3.** Klauvie'yi kaldırırken hook'ları ve VS Code eklentisini de temizleyen bir akış yok. Kullanıcı bugün kaldırmadan önce her araç için "Bağlantıyı kaldır…" demelidir; bu, hook'ları ve onayı birlikte kaldırır. Eklenti VS Code'un Uzantılar görünümünden kaldırılır.
- **TB-4.** Windows'ta çalışma kopyası CRLF olduğu için `npm run format:check` yerelde satır sonu yüzünden dosya listeler. İçerik ve CI temizdir.
- **TB-6.** Playwright testleri yavaş bir CI makinesinde zaman aşımına uğrayabilir. PR #18'de 79 testten 2'si düştü (`language.spec.ts` dil değişimi, 20 sn test sınırı; `popup.spec.ts` pencereye sığma, 5 sn bekleme sınırı). O çalışmada ortanca test süresi 5,8 sn'ydi; karşılaştırılan diğer üç çalışmada 2,9–3,3 sn. Aynı commit yeniden çalıştırılınca 79 testin tamamı geçti. PR #23'te iki neden bulundu ve düzeltildi, sınırlar değiştirilmedi: `VieCanvas.test.tsx` geç çalışan bir etkiyi beklemeden sınıyordu; popup'ın sığma testi, ekran kartı olmayan makinede uzun süren 3B yüklemeyi bekliyordu (düzen testi artık 3B kapalı çalışır). Windows'ta disk yavaşladığında servis testlerinin zaman aşımına uğraması ve `language.spec.ts` açık kaldı.
- **TB-7.** `two_processes_migrate_one_v2_database_only_once` testi 24 Aralık 2026'da bir kez düştü, ardından 104 tekrarda geçti. Kanıtlanmamış varsayım: göç sırasında gelen `Busy`, `StorageError::Migration` içine sarılıyor (`migrations.rs`), test ise yalnızca çıplak `Busy` hatasını yeniden deniyor. Doğrulanırsa uygulamanın bu hatayı açılışta nasıl karşıladığı da incelenmeli.
- **TB-8.** `binaries/klauvie-hook/tests/delivery.rs` içindeki bir test PR #26'nın Windows CI çalışmasında bir kez zaman aşımına uğradı (IPC sınırı 500 ms), yeniden çalıştırılınca geçti. Sınır değiştirilmedi.

## 8. İlk kurulum (KL-015)

Akış ve kurallar [ONBOARDING.md](ONBOARDING.md) içindedir.

- **IK-1. Bridge paketi kurulumda her zaman yok.** Hook, Klauvie Bridge ve Klauvie'nin onayı artık ilk kurulumdan verilir. Bridge paketi (`.vsix`) dağıtıma girmediği için ([DE-1](#6-dağıtım-engelleri)) yalnızca geliştirme derlemesinde bulunur; paket yoksa ekran bunu söyler.
- **IK-2. Algılamanın göremedikleri.** `--extensions-dir`, başka bir `CLAUDE_CONFIG_DIR` ve `PATH` dışındaki kurulumlar bulunmaz. Ekran, sağlayıcı bulunamadığında da devam etme yolu sunmalı.
- **IK-3. Soğuk açılış ölçülmedi.** Algılama süresi yalnızca dosyalar önbellekteyken ölçüldü.
- **IK-5. 320 px genişlikte içerik kayboluyor (kabul edilmiş ihlal).** İlk kurulum ekranları 320 px genişlikte sığmaz; başlık ve seçenek metinleri kesilir (WCAG 2.2, SC 1.4.10). Karar ve gerekçe [DECISIONS.md §11](DECISIONS.md) içindedir. Asıl çözüm, bu ekranlar için ayrı bir dar düzen yazmak ve pencerenin en küçük boyutunu düşürmektir. Sorumlu: proje sahibi.
- **IK-6. Bozuk ayar dosyasının metni kesin konuşuyor.** Sağlayıcının ayar dosyası okunamayacak kadar bozuksa kart "Eklenmiş ama onarılması gerekiyor" der; oysa hook hiç eklenmemiş olabilir. Dosya değiştirilmez, yalnızca metin düzeltilmeli.
- **IK-7. Kimliksiz olay iki kez gelirse iki bildirim oluşur.** Sağlayıcı olay kimliği vermediğinde (`EventIdentity::Missing`) aynı `Stop` olayının ikinci teslimi yinelenen sayılmaz. Bugünkü sözleşme budur; değişirse gerçek ikinci bir olay da yutulabilir.

## 9. Ürün kararları

Açık kararlar [DECISIONS.md §12](DECISIONS.md) içindedir. KL-014G, 23 Aralık 2026'da proje sahibinin kabulüyle kapandı. Buradaki maddeler o kapanıştan sonra da açıktır.

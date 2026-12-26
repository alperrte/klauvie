# Backlog

Klauvie'nin açık işlerinin tek listesi. Son güncelleme: 26 Aralık 2026 (KL-018.1).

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
| LV-12 | Claude limit eklentisi | Yüklenmesi, olayı alması ve komutu çalıştırması Claude Code 2.1.358 ile yalıtılmış bir klasörde görüldü. O oturumda plan hesabı yoktu, bu yüzden gerçek yüzdeler görülmedi |
| LV-6 | Codex `SessionEnd` | Hook olayı ilk kez canlı geldi (23 Aralık 2026 18:13:20). `Subagents` onayı olmadığı için duruma etkisi olmadı; onaylı etkisi denenmedi |
| LV-7 | `StopFailure` ve gerçek limit dolması | Yalnızca örnek veriyle test edildi |
| LV-8 | İçerik çıkarımı | Soru ve izin metinleri gerçek yüklerle tek tek karşılaştırılmadı |
| LV-9 | Donanım ve süre | Düşük güçlü bilgisayar, farklı DPI'li çoklu monitör ve günler süren çalışma ölçülmedi |
| LV-11 | Popup'ın erken kapanması | Bir kez, testler bilgisayarı tam yüklerken, popup 8 yerine yaklaşık 4,3 sn sonra kapandı. İki tekrarda olmadı, nedeni bulunmadı |

## 3. Oturum durumu

- **OD-1. "Durduruldu" yeni istemle hemen kalkmaz.** Durumu yalnızca doğrulanmış olaylar değiştirir. Yeni istemden sonra ilk dosya yazma, izin, soru veya bitiş olayına kadar "Durduruldu" görünür. "Hazır" ise `Stop` onaylıysa yeni istemle kalkar.
- **OD-2. Claude izni turun ortasında kapanmaz.** İzin verildikten sonra bekleme, turun `Stop` olayına kadar kalır. Hook belgelerinde iznin yanıtlandığını bildiren bir olay yok; `PermissionRequest` araç çağrısının kimliğini de taşımaz, bu yüzden sonraki bir araç olayı hangi izne ait olduğunu kanıtlamaz. Claude **soruları** KL-016 ile yanıtlandığı anda kapanır (`PostToolUse(AskUserQuestion)`). Şunlar turun sonuna kadar bekler: aynı bekleyişte ikinci bir istek geldiyse, önce açık kalmış bir izin varsa ve Codex soruları (aracı yanıtı beklemeden tamamlanır).
- **OD-3. Kesinti olayı diske hemen yazılmaz.** Kuyruktayken uygulama kapanırsa "Durduruldu" kaybolabilir; oturum yeniden açılışta "son bilinen" olarak görünür.
- **OD-4. Migration 005 öncesi takılı satırlar.** Tur kimliği olmayan eski bekleme satırları kendiliğinden kapanmaz. Tahminle kapatılmaz; aday çözüm ayrı onay ister.
- **OD-5. Geçmiş listeleri.** Çözülmüş bir soru, geçmişte hâlâ bekliyormuş gibi okunmamalı. Masa ve çekmece düzeltildi, diğer yüzeyler gözden geçirilmeli.
- **OD-6. "Son bilinen" oturumların masadaki notlarında güncellik uyarısı eksik.**
- **OD-7. Kapanan "Hazır" oturum geçmişten silinemez.** `SessionEnd` hazır durumunu korur, silme ise yalnızca bitmiş veya durumu bilinmeyen oturumları kabul eder. Böyle bir oturum gizlenebilir. Silme isteği hata vermeden "0 kayıt" döndürür. Kuralın değişip değişmeyeceği sahip kararıdır.
- **OD-8. Sunucu ile derleme ayırt edilemiyor.** Claude, arka plandaki bir komutun hiç bitmeyecek olduğunu bildirmez. Geliştirme sunucusu açan bir sohbette ilk 15 dakika bitiş bildirimi gelmez. Ayrıntı: [DESKTOP.md](DESKTOP.md) "Ajan yaşam döngüsü".
- **OD-9. Klauvie yönetici olarak çalışmaz.** Yönetici yetkisiyle açılan bir süreç, oluşturduğu dosyaları Yöneticiler grubunun üzerine yazar; Klauvie yalnızca kullanıcının kendi dosyalarını kabul eder. UAC kapalıysa her başlatma böyledir. İlk başlatma yönetici olarak yapılmışsa geride klasör kalmaz (KL-018.1), sonraki normal başlatma çalışır. Yöneticiler grubunu kabul etmek güvenlik kuralını gevşetir ve ayrı bir karar ister.

## 4. Kullanım limitleri

- **UL-1. Claude `get_usage` deneysel.** VS Code paneliyle uyumlu, terminal açmayan ve ücret üretmeyen resmi kaynak olarak yalnızca bu bulundu ([Agent SDK başvurusu](https://code.claude.com/docs/en/agent-sdk/typescript)). SDK bu yöntemi "değişebilir, güvenmeyin" diye işaretliyor. Yanıt değişirse Klauvie yüzde göstermez, nedenini yazar. Her Claude Code büyük sürümünde yeniden denenmeli.
- **UL-2. Limit eklentisi deneysel.** `session.measure` belgelenmiştir ama eklenti arayüzü yenidir ve değişebilir. Olay gelmezse Klauvie yüzde göstermez. Her Claude Code büyük sürümünde `claude plugin validate` ve bir gerçek sohbetle yeniden denenmeli.

## 5. Oturuma Git

- **OG-1. Codex için belgelenmiş bir bağlantı yok.** Kullanılan yol eklentinin güncellemesiyle bozulabilir. Bozulursa Klauvie sohbet açmaz ve nedenini söyler.
- **OG-2. Kapalı Claude sohbetine gidilmez.** Agent SDK kaldırılınca (KL-017C) kapalı bir sohbetin hâlâ var olduğunu gösteren belgelenmiş, model çağırmayan bir yol kalmadı. Klauvie sohbetin açık olmadığını söyler ve bir şey açmaz. Olası yol, hook'un bildirdiği `transcript_path` dosyasının yalnızca varlığına bakmaktır; sohbet dosyalarına dokunduğu için sahip kararı gerekir.
- **OG-3. VS Code'un izin sorusu görünmüyor.** VS Code bir eklentinin bağlantısını ilk açışta sorarsa Klauvie bunu ancak süre dolunca, genel bir ipucuyla söyleyebilir. VS Code bu soruyu eklentilere bildirmez.

## 6. Dağıtım engelleri

Aşağıdakiler çözülmeden Klauvie veya VS Code eklentisi dağıtılmaz. Bu bölüm hukuki görüş değildir.

| No | Engel | Resmi kaynak ne diyor | Gereken |
| --- | --- | --- | --- |
| DE-1 | **Çözüldü (KL-017C, 25 Aralık 2026).** Klauvie Bridge, `@anthropic-ai/claude-agent-sdk` paketini içeriyordu | Paket "All rights reserved" lisanslıdır; MIT lisansı onu kapsamaz | Paket kaldırıldı. Eklentinin bağımlılığı yok; adları ve açık oturumları Claude Code'un belgelenmiş `claude agents --json` komutundan okur. İşlev farkı: OG-2 |
| DE-2 | Klauvie, limitleri okumak için kullanıcının kendi `claude.exe` programını başlatır | [Agent SDK sayfası](https://code.claude.com/docs/en/agent-sdk/overview): önceden onay olmadan üçüncü taraf ürünler claude.ai girişi veya limitleri sunamaz | **Dağıtım için çözüldü (25 Aralık 2026):** özellik dağıtılan sürümden çıktı. Yalnızca `personal-claude-limits` ile derlenen kişisel sürümde var; yayın kanalıyla birlikte derlenemez. Dağıtılan sürüm belgelenmiş durum satırını kullanır. Kişisel kullanımın izinli olduğu da açıkça yazmıyor; Anthropic'in yazılı yanıtı yalnızca bu özelliği dağıtmak istersek gerekir |
| DE-3 | Ad ve görünüm | Ürünler "Claude Code" adını taşıyamaz ve Claude Code gibi görünemez. Doğru ve düz metinle anmak serbesttir ([Claude](https://code.claude.com/docs/en/legal-and-compliance), [OpenAI](https://openai.com/brand/)) | **Belgeler için yapıldı (KL-017E, 25 Aralık 2026):** resmî logo yok, bağımsızlık cümlesi README'de ve ASSET_LICENSES'ta. Kalan: Klauvie adının marka araştırması yapılmadı; mağaza veya site metni yazılırsa aynı kural geçerli |
| DE-4 | Vie'nin sesi | **Proje sahibinin beyanı (25 Aralık 2026):** 32 kaydın tamamı ücretli Starter aboneliği sırasında, Vie için Voice Design ile tasarlanan özgün sentetik sesle üretildi; 26 Aralık 2026'da yeniden doğrulandı. [ElevenLabs koşulları](https://elevenlabs.io/terms-of-use) ücretli planda ticari kullanıma izin verir ve çıktının haklarını kullanıcıda bırakır. Konuşma kayıtlarının bir uygulamayla dağıtımını adıyla anan bir madde bulunamadı | **Karar (26 Aralık 2026):** 32 kayıt pakette kalır, depoda olmaz (DEC-029). [ASSET_LICENSES.md](../ASSET_LICENSES.md#vies-voice) sesin kullanımını ElevenLabs'in koşullarına ve [kullanım politikasına](https://elevenlabs.io/use-policy) bağlar ([AUDIO.md](../assets/vie/audio/AUDIO.md)). ElevenLabs'e sorulmadı. Eski kayıtları içeren yerel `backup/feat-vie-companion-before-voice-cleanup` dalı hiçbir zaman push edilmez |
| DE-5 | Marka varlıklarının son onayı | KL-017: geçici kırpmalar ve harf rozetleri kaldırıldı; yonca, sağlayıcı işaretleri ve uygulama ikonları özgün çizimdir. Üç yonca seçeneğinden onaylı kimliğe en yakın olan seçildi | Kapandı: ürün sahibi 26 Aralık 2026'da yoncayı kesin olarak onayladı |
| DE-6 | İmza ve kurulum | **Kurulum paketi hazır (KL-018A, 25 Aralık 2026):** `npm run installer`, `klauvie-hook.exe` ile Klauvie Bridge'i içeren NSIS paketini üretir; program ve veri klasörleri ayrıdır ([INSTALLATION.md](INSTALLATION.md)). Paketin Windows kod imzası yok | İlk deneme sürümü için kod imzası alınmayacak (sahibin kararı); eksikliği belgelerde yazılı. İleride SignPath (DEC-017) |
| DE-7 | Güncelleme anahtarı | Üretim anahtarı 0.1.0-beta.1 ile geldi, açık anahtar `tauri.conf.json` içindedir. Özel anahtar yalnızca proje sahibindedir ([UPDATES.md §3](UPDATES.md)) | Sürekli iş: anahtar klasörünün çevrimdışı yedeği. Kaybolursa kurulu kopyalar güncellenemez |

## 7. Teknik borç

- **TB-8.** `binaries/klauvie-hook/tests/delivery.rs` içindeki bir test PR #26'nın Windows CI çalışmasında bir kez zaman aşımına uğradı, yeniden çalıştırılınca geçti. Kök neden kanıtlanmadı ve hata yerelde üretilemedi. Olası yol: sunucu yanıtı kalıcı commit'ten sonra verir ve bütün istek 500 ms ile sınırlıdır; yerelde bu yol 10–12 ms sürüyor, diski yavaşlayan bir CI makinesinde sınırı aşabilir. Üründe kayıt kaybolmaz: hook sonucu "bilinmiyor" sayar, commit tamamlanır ([STORAGE.md](STORAGE.md)). Daha önce Windows'ta disk yavaşladığında servis testlerinin de zaman aşımına uğradığı görülmüştü; aynı neden olabilir. Sınır ve test değiştirilmedi; tekrar görülürse CI günlüğündeki süreler incelenmeli.

## 8. İlk kurulum (KL-015)

Akış ve kurallar [ONBOARDING.md](ONBOARDING.md) içindedir.

- **IK-1. Bridge paketi geliştirme derlemesinde kendiliğinden yok.** Kurulum paketi `.vsix` dosyasını içerir (KL-018A). `--no-bundle` derlemesinde ayrı bir komutla üretilir; programın yanında yoksa ekran bunu söyler.
- **IK-2. Algılamanın göremedikleri.** `--extensions-dir`, başka bir `CLAUDE_CONFIG_DIR` ve `PATH` dışındaki kurulumlar bulunmaz. Ekran, sağlayıcı bulunamadığında da devam etme yolu sunmalı.
- **IK-3. Soğuk açılış ölçülmedi.** Algılama süresi yalnızca dosyalar önbellekteyken ölçüldü.
- **IK-5. 320 px genişlikte içerik kayboluyor (kabul edilmiş ihlal).** İlk kurulum ekranları 320 px genişlikte sığmaz; başlık ve seçenek metinleri kesilir (WCAG 2.2, SC 1.4.10). Karar ve gerekçe [DECISIONS.md §11](DECISIONS.md) içindedir. Asıl çözüm, bu ekranlar için ayrı bir dar düzen yazmak ve pencerenin en küçük boyutunu düşürmektir. Sorumlu: proje sahibi.
- **IK-7. Kimliksiz olay iki kez gelirse iki bildirim oluşur.** Sağlayıcı olay kimliği vermediğinde (`EventIdentity::Missing`) aynı `Stop` olayının ikinci teslimi yinelenen sayılmaz. Bugünkü sözleşme budur; değişirse gerçek ikinci bir olay da yutulabilir.

## 9. Ürün kararları

Açık kararlar [DECISIONS.md §12](DECISIONS.md) içindedir. KL-014G, 23 Aralık 2026'da proje sahibinin kabulüyle kapandı. Buradaki maddeler o kapanıştan sonra da açıktır.

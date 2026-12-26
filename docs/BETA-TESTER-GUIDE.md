# Klauvie beta test rehberi

Klauvie'yi ilk deneyenler için. Kurulum yaklaşık on dakika sürer.

## Klauvie nedir?

Klauvie, VS Code'daki Claude Code ve Codex sohbetlerini izleyen küçük bir Windows uygulamasıdır. Bir sohbet sana soru sorduğunda, izin istediğinde ya da işini bitirdiğinde ekranın kenarından Vie çıkar ve haber verir. "Oturuma git" dediğinde seni o sohbete götürür.

Klauvie senin yerine yanıt vermez ve izin vermez. Verilerin bilgisayarında kalır; hesap, reklam ve telemetri yoktur.

**Gerekenler:** 64 bit Windows 11 (veya Windows 10; orada henüz denenmedi), VS Code ve içinde Claude Code veya Codex.

## 1. İndir

[Sürümler sayfasını](https://github.com/alperrte/klauvie/releases) aç, en üstteki sürümden adı `_x64-setup.exe` ile biten dosyayı indir. Dosyayı başka bir yerden alma.

## 2. Dosyayı kontrol et (önerilir)

İndirdiğin klasörde PowerShell aç ve şunu yaz:

```powershell
Get-FileHash .\Klauvie_*_x64-setup.exe -Algorithm SHA256
```

Çıkan değer, sürüm sayfasındaki SHA-256 değeriyle aynı olmalı. Büyük ve küçük harf farkı önemli değil. Değer farklıysa dosyayı çalıştırma ve haber ver.

## 3. Kur

Dosyayı çalıştır. Yönetici izni istemez. Klauvie'yi "Yönetici olarak çalıştır" ile açma: verilerini açamaz.

**Windows bir uyarı gösterebilir.** İlk sürümün Windows sertifikası yok, bu yüzden SmartScreen "Windows kişisel bilgisayarınızı korudu" diyebilir. SHA-256 değeri tuttuysa **Ek bilgi**, sonra **Yine de çalıştır** de. Hiçbir Windows güvenlik ayarını kapatman gerekmez. Bilgisayarın kurulumu tamamen engelliyorsa zorlama, bana yaz.

## 4. Claude Code veya Codex'i bağla

İlk açılışta yedi kısa adım vardır:

1. Dilini ve Vie'nin sana nasıl hitap edeceğini seç.
2. Kullandığın araçları işaretle.
3. **Bağlantıları hazırla.** Klauvie, aracın ayarlarına "hook" denen küçük bir kayıt ekler. Bir şey olduğunda araç Klauvie'ye bununla haber verir. Eklemeden önce neyi değiştireceğini gösterir ve yedek alır.
4. **Codex kullanıyorsan:** Codex yeni hook'ları kendi Hooks ekranında incelemeni ister. Yalnızca Klauvie klasöründeki `klauvie-hook.exe` dosyasını çalıştıranlara güven.
5. Aracında bir sohbete her zamanki gibi mesaj yaz. İlk olay gelince Klauvie hangi olayları izleyeceğini sorar; istediklerini seçip onayla. **Bu onay olmadan bildirim gelmez.**

Bir adımı atlarsan sonra **Ayarlar → Entegrasyonlar** ekranından tamamlayabilirsin.

## Klauvie Bridge ne işe yarar?

"Oturuma git" düğmesinin doğru VS Code penceresini ve sohbeti bulmasını sağlayan küçük bir VS Code eklentisidir. İsteğe bağlıdır; bildirimler onsuz da gelir. Kurulumdayken veya **Ayarlar → Entegrasyonlar** ekranından eklenir. VS Code o sırada açıksa Ctrl+Shift+P'ye bas, **Reload Window** yaz ve Enter'a bas. Süren bir iş varsa önce bitmesini bekle.

Bridge, kapattığın bir Claude sohbetini yeniden açamaz.

## 5. İlk bildirimi dene

1. Claude Code veya Codex'te kısa bir şey iste, örneğin "Bu projeyi tek cümleyle anlat."
2. Yanıt bitince Vie ekranın kenarında görünmeli.
3. **Oturuma git** düğmesine bas ve doğru sohbetin açıldığına bak.

Claude arka planda bir komut veya ajan çalıştırırken "bitti" bildirimi gelmez, iş tamamlanınca gelir. O sırada sana soru işaretiyle biten bir soru yazarsa Klauvie bunu hemen söyler.

Gelmediyse **Ayarlar → Entegrasyonlar** ekranında **Bağlantıyı kontrol et** de. Klauvie kapalıyken olanlar bildirilmez. Pencereyi kapatmak Klauvie'yi kapatmaz, saatin yanındaki simgede çalışmayı sürdürür.

## 6. Vie'yi kendine göre ayarla

**Ayarlar → Vie ve kişiselleştirme** ekranında ses düzeyini, Vie'nin ne zaman konuşacağını ve hareketliliğini seçersin. Sesi tamamen kapatabilir, 3D yerine sabit resim kullanabilirsin.

**Claude limitleri** deneyseldir ve kapalı gelir. **Ayarlar → Entegrasyonlar** ekranında **Limitleri aç…** dersen 5 saatlik ve haftalık limitin görünür. Claude Code 2.1.287 veya üstü gerekir; açık sohbetlerde, sohbeti yeniden açınca başlar. Gerçek bir planın yüzdeleriyle henüz karşılaştırılmadı: Claude'un kendi kullanım ekranındaki değerle uyuşmazsa haber ver. Codex limitleri bağlantıyı onaylayınca gelir.

## 7. Güncelleme

Yeni sürüm çıkınca Klauvie haber verir. **Ayarlar → Hakkında** ekranında **Şimdi güncelle**, sonra **Yeniden başlat ve kur** de. Ayarların ve geçmişin kalır.

## Hata veya fikir bildir

[Buradan bir form seç.](https://github.com/alperrte/klauvie/issues/new/choose) Türkçe yazabilirsin, GitHub hesabı gerekir. **Kayıtlar herkese açıktır:** ekran görüntüsünde özel proje adı, sohbet içeriği veya anahtar olmasın. GitHub hesabın yoksa bana doğrudan yaz.

Birkaç gün kullandıktan sonra şu soruları yanıtlarsan çok işime yarar:

1. Kurulumda nerede zorlandın?
2. En çok hangi özelliği kullandın?
3. Vie yardımcı mı oldu, dikkatini mi dağıttı?
4. Bildirimler zamanında geldi mi?
5. "Oturuma git" doğru sohbeti açtı mı?
6. Kullanım limitleri işine yaradı mı?
7. Yavaşlama, ısınma veya başka bir performans sorunu gördün mü?
8. Klauvie'yi kullanmaya devam eder misin?
9. Eksik olan en önemli şey ne?
10. İleride tek seferlik bir ücret olsa öder miydin?

## Kaldırma

**Windows Ayarları → Uygulamalar → Klauvie** üzerinden kaldır. Sihirbaz, Klauvie'nin hook'larını da kaldırmayı sorar; **Evet** de. Geçmişin ve ayarların, sen silmeyi seçmedikçe bilgisayarında kalır. Klauvie Bridge'i VS Code'un Uzantılar bölümünden ayrıca kaldır.

Ayrıntılar: [kurulum rehberi](INSTALLATION.md#windowsta-kurulum) · [gizlilik](../PRIVACY.md#gizlilik)

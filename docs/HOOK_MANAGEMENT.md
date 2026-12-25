# KL-004 · Hook yönetimi

Installer herhangi bir sağlayıcı hook’u kurmaz. İlk açılışta **Connect Your Agents** ekranı salt okunur keşif adaylarını gösterebilir. Kullanıcı hedefleri seçip onaylar veya **Skip for now** ile geçer. Daha sonra **Settings → Integrations** üzerinden kontrol, onarım ve kaldırma yapılabilir.

- Keşif çağıranın sağladığı kullanıcı kökünü, erişilebilir `CLAUDE_CONFIG_DIR` ve `CODEX_HOME` değerlerini, elle eklenen dizinleri ve belirtilen proje dizinlerini kontrol eder. Çözümlenen dizin ve sağlayıcıya göre tekrarları ayıklar. Başka işlemlerin ortamına erişim varsayılmaz.
- `HookPlan::prepare` hedefi, işlemi ve dosya değişikliği gerekip gerekmediğini sunar. `apply` yalnızca bu plan için açık onaydan sonra çalışır. Claude için kullanıcı `settings.json` veya projedeki `settings.local.json`, Codex için `hooks.json` hedeflenir. Codex TOML salt okunur kontrol edilir. Çakışma kontrolü aynı dizindeki bilinen dosyalarla ve çağıranın verdiği katmanlarla sınırlıdır.
- Yalnızca Klauvie’nin tanınan komut grupları eklenir, yenilenir ya da kaldırılır. Değiştirilmiş veya birden çok sahiplik işareti olan gruplarda işlem durur. JSON biçimi yeniden yazılabilir. Orijinal dosyanın baytları ayrı bir yedekte korunur. Geçici dosya aynı dizinde yazılır, eşit sahip/grup/DACL Windows’ta denetlenir ve hedef aynı dosya sistemi içinde değiştirilir. Kullanıcı bu yedekleri sağlayıcı ayar dosyası kadar hassas tutmalıdır.
- Yazıcılar arası kilit, dosya içeriğinin yeniden karşılaştırılması ve Windows’ta yazma paylaşımı kapalı okuma tanıtıcısı, eşzamanlı değişiklikleri denetler. Kilidi kullanmayan başka bir uygulamanın son kontrolden hemen sonra yolu değiştirmesi atomik olarak algılanamaz. Gerçek profil üzerinde uygulama, sağlayıcı ve ayar düzenleyicisi kapalıyken kullanıcı onayıyla planlanmalıdır. Bilinmeyen ACL, erişim koruması, reparse point veya çakışmada değişiklik reddedilir.
- Proje güveni ve hook incelemesi sağlayıcının kendi arayüzünde kalır. Test fixture’ları gerçek sağlayıcı ayarları üzerinde çalışmaz.
- Codex komutu Windows’ta sistem dizinindeki Windows PowerShell’i mutlak yoldan çağırır. Aynı komut PowerShell oturum kabuğunda ve `cmd.exe` yedeğinde çalıştığı için ayrı `commandWindows` alanı gerekmez. Kabukta güvenle temsil edilemeyen yol reddedilir. Eski komut biçimi yalnızca tanınan Klauvie grubunda ve açık onaylı onarım sırasında taşınır. Codex, değişen hook tanımının yeniden incelenmesini ister. [Codex hook şeması ve Trust](https://learn.chatgpt.com/docs/hooks#review-and-trust-hooks)
- Codex hook'larının süre sınırı 10 saniyedir (23 Aralık 2026'ya kadar 2 saniyeydi). Hook'un kendi gönderim sınırı 0,5 saniyedir; kalan pay, hook'u başlatan PowerShell içindir. Boştaki bilgisayarda yalnızca bu başlangıç 0,7–1 saniye ölçüldü. Eski 2 saniyelik kurulum çalışmaya devam eder ve bağlı görünür (`timeLimitOutdated`). Entegrasyonlar ekranındaki "Süreyi yenile…" isteğe bağlıdır: yalnızca onaylı onarımla yenilenir ve Codex yeniden inceleme ister. Başka bir fark varsa kurulum "onarılmalı" görünür. Claude hook'larının sınırı 2 saniyede kaldı.

## Uygulama içinden kurulum, onarım ve kaldırma (KL-014G.3, KL-015C)

Entegrasyonlar ekranı ve ilk kurulumun 4. ekranı aynı iki adımı kullanır. Onaysız hiçbir dosya değişmez.

1. **Hook'u ekle…**, **Onar…** (`repairHooks`) veya **Bağlantıyı kaldır…** (`removeHooks`) bir plan hazırlar (`plan_provider_setup`). Pencere ne olacağını, yedek alınıp alınmayacağını ve Codex'in yeniden inceleme isteyeceğini düz dille yazar. Dosya yolu ile eklenecek, yenilenecek ve kaldırılacak hook'lar "Teknik ayrıntı" altındadır.
2. Kullanıcı onaylayınca plan uygulanır (`apply_provider_setup`). Arayüz yalnızca plan kimliğini gönderir, dosya yolu veya içerik gönderemez.

- Plan 10 dakika geçerlidir ve bir kez kullanılır. Dosya plandan sonra değiştiyse işlem durur.
- Uygulamadan sonra bağlantı kontrolü yeniden çalışır. Kayıtlı güven onayı genişlemez.
- Klauvie, Codex hook incelemesini kullanıcı adına onaylamaz.
- **Kaldırma:** yalnızca Klauvie'nin tanınan hook grupları çıkarılır; diğer hook, izin, eklenti ve MCP ayarları kalır. Önce dosya değişir, sonra izleme onayı silinir. Dosya değiştirilemezse onay ve çalışan bağlantı olduğu gibi kalır. Durum satırı ayrı bir ayardır ve kaldırılmaz; pencere bunu söyler. Geçmiş ve bildirimler silinmez.
- Çıkarılacak hook yoksa veya yapılandırma artık bulunamıyorsa ekran yalnızca izleme onayını geri almayı önerir.
- **Taşınma:** hook'lar, çalışan uygulamanın yanındaki `klauvie-hook.exe` dosyasını gösterir. Klauvie başka bir klasöre taşınırsa (örneğin installer ile) **Onar…** aynı grupları yeni yola çevirir ve yinelenen kayıt bırakmaz. Installer bu dosyayı uygulamanın yanına koymalıdır ([BACKLOG.md](BACKLOG.md), DE-6).

## Uygulama kaldırılırken (KL-018A)

Kaldırma sihirbazı, programı silmeden önce hook'ların kaldırılmasını ayrıca sorar ve bu işi Klauvie'nin kendisine yaptırır (`klauvie-desktop.exe --remove-integrations`, `crates/klauvie-app/src/uninstall.rs`). Pencere açılmaz, runtime başlamaz.

- Kullanıcı düzeyindeki ayarlara ve Klauvie'nin bildiği proje klasörlerine bakılır. Yalnızca **bu kurulumun** `klauvie-hook.exe` dosyasını başlatan kayıtlar çıkarılır; başka bir Klauvie kopyasınınkiler ve diğer araçlarınkiler kalır.
- Durum satırı da geri alınır, kullanıcının önceki komutu yerine gelir. Hook'ları kaldırılan yapılandırmanın onayı silinir. Bu adım hiçbir zaman onay eklemez.
- Elle değiştirilmiş kayıtlar kalır. Sihirbaz bunu ve okunamayan dosyaları, çıkış kodundaki bitlere bakarak kullanıcıya söyler.
- Klauvie açıkken kayıtlarını kimseyle paylaşmaz (`StoppedRuntime` aynı kilidi ister); sihirbaz önce Klauvie'yi kapatmayı sorar.
- Güncelleme ve üzerine kurma hook'lara dokunmaz.

## Claude durum satırı (KL-014G.3)

Claude Code, terminal oturumlarında plan limitlerini `statusLine` komutuna verir (https://code.claude.com/docs/en/statusline.md). Klauvie bu ayarı yalnızca onaylı bir Claude kullanıcı yapılandırmasında, aynı iki adımlı onayla değiştirir (`installStatusLine`, `removeStatusLine`).

- Tek bir durum satırı olabilir. Kullanıcınınki varsa `klauvie-hook claude-statusline --then <hex>` onu aynı girdiyle ve Claude'un kullandığı kabukla çalıştırır; çıktısı ve çıkış kodu geçer. `padding` ve `refreshInterval` değişmez.
- Özgün komut yeni komutun içindedir, bu yüzden kaldırma işlemi onu aynen geri koyar.
- Elle değiştirilmiş bir Klauvie kaydı tanınmaz ve ona dokunulmaz.
- İletilen alanlar: oturum kimliği, oturum adı, 5 saatlik ve 7 günlük kullanım yüzdesi ile sıfırlanma zamanı. Başka alan okunmaz.
- Alıcı yalnızca onaylı Claude yapılandırmalarının raporunu kabul eder. Klauvie kapalıyken komut sessizce geçer.
- Durum satırı VS Code panelinde çalışmaz (https://github.com/anthropics/claude-code/issues/118165). Panel sohbetleri limitleri bu yolla güncellemez; onlar için aşağıdaki eklenti vardır.

## Claude limit eklentisi (KL-018.1, deneysel)

Claude Code, eklentilere her yanıttan sonra `session.measure` olayını verir; olay, son yanıtın bildirdiği limitleri taşır ([belge](https://code.claude.com/docs/en/plugins/mods/overview)). Klauvie bunun için kullanıcının Claude klasörüne küçük bir eklenti ekler: `skills/klauvie-limits`. Olay VS Code panelinde de terminalde de çalışır ve Claude Code 2.1.287 veya üstünü ister.

- **Onay:** yalnızca onaylı bir Claude kullanıcı yapılandırmasında, aynı iki adımlı planla eklenir ve kaldırılır (`installLimitsPlugin`, `removeLimitsPlugin`). Kendiliğinden açılmaz. Hiçbir ayar dosyası değişmez.
- **Veri:** eklenti `klauvie-hook claude-statusline` komutunu çalıştırır ve ona yalnızca oturum kimliğini, 5 saatlik ve 7 günlük yüzdeyi ve yenilenme zamanlarını verir. Alıcı, PanelTrust kuralı ve kayıt durum satırıyla aynıdır.
- **İstek yoktur:** eklenti Claude'a veya hesaba bir şey sormaz. Bu yüzden yoklama aralığı, yeniden deneme veya hız sınırı da yoktur. Jeton, sohbet ve ileti okunmaz.
- **Eski değer:** yalnızca yeni bir yanıtın ölçümü iletilir. Eski bir ölçüm yeni zamanla gönderilmez; değer yoksa bir şey gönderilmez.
- **Kapalı Klauvie:** komut sessizce geçer. Eklentideki bir hata Claude'un olayını durdurmaz.
- **Başkasının dosyası:** aynı adlı ama Klauvie'nin tanımadığı bir klasöre ve bağlantılara (symlink) dokunulmaz. Klasörde kullanıcının bir dosyası varsa klasör kalır.
- **Kaldırma:** kaldırıcı, bu kuruluma ait eklentiyi hook'larla birlikte siler. Açık bir sohbet yeniden açılana kadar eklentiyi kullanmayı sürdürebilir.
- **Çalışmadığı yerler:** `disableAllHooks`, `--safe-mode`, `--bare` ve eklentileri kapatan kurum ayarları.

## Claude hesap sorgusu (KL-014G.3)

Terminal açmadan limit okumanın yolu, Agent SDK'nın `get_usage` kontrol isteğidir. Klauvie bunu, kullanıcının VS Code eklentisiyle kurulu `claude.exe` programını kısa süreliğine başlatarak sorar. Hiçbir ayar dosyası değişmez.

- **Derleme:** bu sorgu yalnızca `personal-claude-limits` özelliğiyle derlenen kişisel sürümde vardır (`npm run build:personal`). Normal ve dağıtılan sürümlerde program hiç başlatılmaz; kaynaklar eklenti ve durum satırıdır.
- **Koşul:** kişisel sürümde de varsayılan olarak kapalıdır. Kullanıcı Entegrasyonlar ekranında, ne yapıldığını anlatan pencereyi onaylayarak açar (`set_claude_limits`). Kullanıcının kendi Claude bağlantısı için geçerli bir PanelTrust onayı da gerekir. Onay kaldırılınca bu tercih de kapanır ve yeni bir onay onu geri açmaz.
- **Çağrılar:** `klauvie_adapters::ControlCall` tam listedir: `initialize` ve `get_usage`. Kullanıcı mesajı gönderen bir çağrı yoktur.
- **Yalıtım:** araç, MCP sunucusu ve ayar kaynağı yüklenmez, bu yüzden kullanıcının hook'ları çalışmaz. Oturum kaydı tutulmaz. Klauvie jeton okumaz; oturumu Claude'un kendi programı kullanır.
- **Maliyet kanıtı:** 23 Aralık 2026'daki gerçek denemede maliyet, model isteği ve hook sayısı 0'dı; günlükte tek ağ isteği kullanım sorgusuydu. Bunun token harcamadığını söyleyen resmi bir cümle bulunamadı.
- **Zamanlama ve sınırlar:** Codex okumasıyla aynıdır (aşağıda).
- **Eski kopya:** program, sunucuya sormadığında veya ulaşamadığında son aldığı değerleri tekrarlar ve bunu yanıtta söylemez. Bu yüzden Klauvie, değerlerin alınma zamanını Claude'un durum dosyasından (`.claude.json`, `cachedUsageUtilization.fetchedAtMs`) okur; dosyadan başka bir değer almaz. Ekrandaki okuma zamanı budur. Zaman yoksa veya 10 dakikadan eskiyse okuma başarısız sayılır. Bu alan belgelenmemiştir; kalkarsa değer gösterilmez.
- **Ağ ayarı:** `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` kullanılmaz, çünkü programın limitleri sormasını da engeller ve eski kopyayı döndürtür (23 Aralık 2026'da görülen yanlış değerlerin nedeni). Yerine telemetri, hata bildirimi ve otomatik güncelleme ayrı ayrı kapatılır.
- **Belirsizlik:** isteğin yanıt biçimi deneyseldir. Tanınmayan yanıt değer üretmez, hata sayılır ve sonra yeniden denenir.

## Codex App Server okuması (KL-014G.3)

Codex limitleri ve sohbet adları hook'larla gelmez. Klauvie bunları, kullanıcının VS Code eklentisiyle kurulu `codex.exe` programını kısa süreliğine başlatarak okur. Hiçbir ayar dosyası değişmez.

- **Koşul:** kullanıcının kendi Codex bağlantısı için geçerli bir PanelTrust onayı. Onay kaldırılırsa süren okuma da durur.
- **Çağrılar:** `klauvie_adapters::Call` tam listedir: `initialize`, `account/read` (token yenilemez), `account/rateLimits/read` ve `thread/read` (turlar olmadan). Sohbet başlatan, sürdüren veya değiştiren çağrı yoktur; açık sohbetlerin sunucusuna bağlanılmaz.
- **Gizlilik:** e-posta ve istem metni (`preview`) ayrıştırmada atılır. Hesap, sağlayıcı kimliklerinin tek yönlü özetiyle ayrılır. Hesabın kimin olduğu bilinmiyorsa değer kullanılmaz.
- **Zamanlama:** açılıştan 15 saniye sonra bir kez, ardından yalnızca yeni Codex etkinliğinden sonra ve en az 5 dakika arayla. %75'i geçen bir limit sıfırlandıktan 1 dakika sonra bir kez daha okunur. Codex kullanılmıyorken süreç yoktur.
- **Sınırlar:** toplam 20 saniye, satır başına 1 MiB, 256 satır, düşük öncelik. Süre dolarsa yalnızca Klauvie'nin başlattığı süreç kapatılır. Art arda hatalarda ara 5, 10, 20 ve 60 dakikaya çıkar.

## Bağlantı sağlığı

`HealthCheck::start` sınırlı bir işçi başlatır ve çağıran `poll` veya `cancel` kullanabilir. Sağlık sorgusu onarım yapmaz. Alıcı erişimi, yapılandırma sonucu ve sağlayıcı inceleme ihtimali ayrı alanlardır. Uygulama kimlik doğrulamalı alıcı kontrolünü sağlar. Bir OS çağrısı gecikirse işçi sonucu terk eder ve eşzamanlı kontrol sayısı sekizle sınırlıdır.

| Durum | Anlamı |
| --- | --- |
| `Checking` | Kontrol sürüyor. |
| `Configured` | Beklenen komutlar mevcut. Sağlayıcı teslim kanıtı bekleniyor olabilir. |
| `Verified` | Geçerli dosyaya bağlı canlı panel teslim kaydı ve kimliği doğrulanmış alıcı var. |
| `NeedsRepair` | Beklenen dosya içeriği, hook veya executable değişmiş ya da çakışıyor. |
| `Unknown` | Zaman aşımı, iptal veya güvenilir sonuç alınamaması. |
| `Disconnected` | Yapılandırma dosyası bulunamadı. |

### Dosyadan okunan hook durumu (KL-015A)

`HookState::read` yalnızca dosyayı okur, alıcıya sormaz ve hiçbir şeyi değiştirmez. Kontrol çalışmamışken "hook yok" ile "hook bozuk" böyle ayrılır.

| Durum | Anlamı |
| --- | --- |
| `Absent` | Dosyada tek bir Klauvie hook'u yok. Başkalarının hook'ları bunu değiştirmez. |
| `Installed` | Bütün hook'lar yerinde. Yalnızca süre sınırı eski olabilir. |
| `Broken` | Bir kısmı eksik, eski, değişmiş veya çift; ya da ayar dosyası geçersiz. |
| `Unreadable` | Dosya okunamadı. Hook hakkında bir şey söylenemez. |

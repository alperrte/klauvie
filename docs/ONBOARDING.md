# KL-015 · İlk kurulum

> **Durum:** Ürün akışı 23 Aralık 2026'da onaylandı. KL-015A (altyapı ve algılama) uygulandı. KL-015B ile yedi ekran da hazır ve yeni bir kurulumda uygulama açılınca gösterilir. KL-015C'nin ilk bölümüyle 4. ekran eksik hook'u, ikinci bölümüyle Klauvie Bridge eklentisini, kullanıcının onayladığı pencereden sonra ekler. Üçüncü bölümüyle ilk gerçek etkinlikten sonra Klauvie'nin onayı da kurulumdan verilebilir. Hiçbir ekran kendiliğinden onay vermez.

Hedef: Klauvie, terminal açmadan ve teknik yapılandırma bilgisi gerektirmeden kurulabilmeli.

## Onaylı akış

| No | Adım (`step`) | Ne olur |
| --- | --- | --- |
| 1 | `welcome` | Vie karşılar, dil seçilir |
| 2 | `preferences` | Takma ad, kişilik ve ses |
| 3 | `providers` | Kurulu sağlayıcılar otomatik algılanır |
| 4 | `connections` | Seçilen bağlantılar kurulur (mevcut iki adımlı hook planı ve onayı) |
| 5 | `providerApproval` | Sağlayıcının kendi hook onayı, örneğin Codex'teki inceleme |
| 6 | `verification` | İlk gerçek etkinlik beklenir, hemen ardından Klauvie'nin güven onayı alınır |
| 7 | `celebration` | Vie kutlar, Dashboard'a geçilir |

- Tam pencere, minimal ilerleme göstergesi, atlanabilir adımlar, kaldığı yerden devam.
- Klauvie'nin onayı canlı bir teslim ister (`HealthCheck=Verified`, DEC-023). Bu kural değişmedi. Olağan yeri 6. adımdır; ilk gerçek etkinlik daha 5. ekrandayken gelirse **olayları seç…** düğmesi orada da çıkar.
- Onay penceresi Entegrasyonlar'daki formun aynısıdır. Hiçbir seçenek işaretli gelmez, kullanıcı onaylamadan hiçbir şey gönderilmez. Reddedilen onay pencerede kalır ve nedeni yazılır.
- 5. ekrandaki **Neler izlenebilir?** penceresi, seçilen araçların izlenebilen olaylarını Rust'taki sözleşmeden okur. İzlenemeyenleri (Codex izin istekleri, bazen gelmeyen alt ajan bitişleri, terminal oturumları) açıkça söyler.
- 3. ekrandaki araç seçimi yalnızca bir ekran tercihidir ve arayüzün yerel kaydında durur. Hiçbir aracı bağlamaz veya onaylamaz. Adım geçilse bile işaretli araçlar saklanır; 4. ve 5. ekran yalnızca bu kayda bakar. Hiçbir araç işaretli değilse ikisi de "Henüz bir araç seçmedin" der.
- 4. ekrandaki **Hook'u ekle…** ve **Onar…**, Entegrasyonlar'daki planı ve pencereyi kullanır ([HOOK_MANAGEMENT.md](HOOK_MANAGEMENT.md)). Her seferinde tek bir aracın tek bir ayar dosyası değişir; birinin hatası diğerini etkilemez ve kendi satırında yazılır. Araç kurulu ama ayar klasörü yoksa ekran, aracı bir kez açmayı ister. Bir araçta birden çok yapılandırma eksikse önce kullanıcı yapılandırması önerilir.
- 4. ekrandaki **VS Code'a ekle…** ve **Güncelle…**, Klauvie Bridge'i kurar ([Klauvie Bridge kurulumu](#klauvie-bridge-kurulumu)). Bridge isteğe bağlıdır.
- 5. ekran, Codex hook'una görünen adına bakarak güvenilmesini önermez. Ölçüt komuttur: yalnızca Klauvie klasöründeki `klauvie-hook.exe` çalışmalıdır.
- 4. ve 5. ekranda eksik bir şey varken yalnızca "Şimdilik geç" sunulur, adım `skipped` olarak kaydedilir. "Devam et" ancak seçilen her şey yerindeyse çıkar.
- 6. ekran durumu Rust'tan okur ve "Bağlı" ile "bu açılışta canlı doğrulandı" bilgisini ayrı yazar.
- 5. ve 6. ekran, kullanıcı pencereye dönünce durumu yeniden okur. İlk gerçek etkinlik beklenirken 3 saniyede bir de okur; ekran gizliyken veya sıra kullanıcıdayken (eksik hook, sorun) okumaz. Okuma sağlayıcıya istek göndermez.
- 6. ekrandaki deneme mesajı isteğe bağlıdır. Klauvie yalnızca panoya kopyalar, mesaj göndermez; kullanım hakkından küçük bir pay harcadığını söyler. Yeşil "canlı doğrulandı" yalnızca gerçek bir teslimle çıkar.
- 7. ekranda Vie'nin kutlama animasyonu yalnızca seçilen araçlardan en az biri bu açılışta canlı doğrulandıysa oynar. "Birlikte çalışmaya hazırız" başlığı en az bir "Bağlı" araç ister; yoksa başlık "Neredeyse hazırız" olur. Eksik kalan her durumda söylenir.
- Kurulum, Ayarlar'daki Entegrasyonlar bölümünden yeniden başlatılabilir. Yalnızca kurulumun ilerlemesi başa döner: hook'lar, izleme onayları, oturumlar ve tercihler olduğu gibi kalır.

## Ne zaman açılır

Uygulama açılınca `App` önce kayıtlı ilerlemeyi okur.

| Kayıt | Açılan ekran |
| --- | --- |
| `notStarted` | İlk ekran |
| `inProgress`, `interrupted` | Kayıtlı adım |
| `completed`, `skipped`, `notRequired` | Oturumlar |
| Okunamadı | Oturumlar; kullanıcı kurulumda kilitli kalmaz, kayıt değişmez |

- Kurulum bitince ana ekran onun yerine gelir. Kurulumdaki Vie kapanır ve kaynakları bırakılır; aynı anda iki WebGL bağlamı çalışmaz.
- "Kurulumu atla" veya bitirme kaydedilemezse ekran yine kapanır. Kurulum bir sonraki açılışta kaldığı yerden sorulur.
- Kurulum sürerken bildirim penceresinden gelen "Bildirimi aç" isteği kaybolmaz; kurulum bitince gösterilir.

## İlerleme

Kurallar `klauvie-domain::onboarding` içindedir. Kayıt tek satırdır ([STORAGE.md, Migration 013](STORAGE.md)).

| Durum | Anlamı |
| --- | --- |
| `notStarted` | Yeni kurulum, henüz açılmadı |
| `inProgress` | Bu çalıştırmada sürüyor |
| `interrupted` | Klauvie kapanmadan önce yarım kaldı |
| `completed`, `skipped` | Bitirildi ya da tamamı atlandı |
| `notRequired` | Klauvie, ilk kurulum özelliğinden önce de kullanılıyordu |

- **İlk açılış tespiti:** veritabanı bu açılışta oluşturulduysa `notStarted`, daha eski bir sürümden yükseltildiyse `notRequired` yazılır. Mevcut kullanıcı kurulum ekranına zorlanmaz.
- **`interrupted` saklanmaz.** Kayıtta "sürüyor" yazıyor ama bu çalıştırmada kimse devam etmediyse Rust böyle bildirir. `start` aynı adımdan devam ettirir.
- **İlerlemeyi yalnızca `restart` sıfırlar.** Dil, takma ad, kişilik, ses, geçmiş, hook dosyaları ve güven kayıtları değişmez.
- **Sıra Rust'ta denetlenir.** `advance` ve `skipStep`, ekrandaki adımı (`from`) taşır. Çift tıklama, geç gelen istek veya sırasız geçiş `onboardingMoved` döndürür ve hiçbir şeyi değiştirmez.
- **Biten adım kanıt değildir.** Hook, onay ve bağlantı durumu her zaman kendi kaynağından okunur. Ekranda geri gitmek yalnızca görüntüdür, kayıtlı ilerlemeyi değiştirmez.
- **Sürüm:** her kayıt akış sürümünü taşır (`ONBOARDING_FLOW`, şu an 1). Akış ileride değişirse bitirmiş, atlamış veya muaf kullanıcı yalnızca `newerAvailable` görür; kurulum kendiliğinden açılmaz.

## Kurulum sesleri (KL-016C)

Kurallar `vie/setupVoice.ts` ve `components/onboarding/useSetupVoice.ts` içindedir. Ses tercihi kapalıysa üçü de susar.

| Satır | Ne zaman |
| --- | --- |
| `setup_welcome` | İlk ekranda, Vie'nin selamıyla |
| `setup_verified` | Son ekranda, seçilen araçlardan en az biri gerçek bir olayla doğrulandıysa, kutlama (A03) ile |
| `setup_ready` | Son ekranda, bağlantı kurulduysa ama henüz gerçek olay gelmediyse |

- Bağlantı yoksa veya kurulum atlandıysa son ekran sessizdir.
- Son iki satır tek makbuzu paylaşır: bir kurulumda yalnızca biri söylenir.
- Her satır kurulum başına bir kez söylenir. Geri dönmek, yeniden çizim veya uygulamayı yeniden açmak onu tekrarlamaz.
- Entegrasyonlar'daki "yeniden kur" bilinçli bir başlangıçtır: makbuzlar silinir ve Vie yeniden selamlar.
- Satır çalarken dil değişirse yeni dilde baştan başlar. Çalan satır yoksa dil değişimi ses üretmez.
- Kurulumdan çıkınca selam kesilir, kapanış satırı panoda biter.
- 3D kapalıysa ya da Vie'nin hareketi kesildiyse satır kendiliğinden başlar.

## Dört ayrı soru

| Soru | Cevabı veren |
| --- | --- |
| Kurulu mu? | `environment`: program ve eklentiler |
| Yapılandırılmış mı? | `environment.configurations[].hooks` |
| Onaylı mı? | `panel_trust`: güven kaydı |
| Gerçekten bağlı mı? | `panel_trust`: `liveVerified` |

Biri diğerinin yerine geçmez. Bulunan bir program güvenilir sayılmaz ve bu bulguya dayanarak hiçbir program başlatılmaz.

## Ortam algılama

`klauvie-integrations::environment` yalnızca okur ve yalnızca Windows'taki bilinen yerlere bakar.

| Aranan | Bakılan yerler |
| --- | --- |
| Claude Code | `~/.local/bin`, `%APPDATA%\npm`, `PATH` klasörleri |
| Codex | `%LOCALAPPDATA%\Programs\OpenAI\Codex\bin`, `%APPDATA%\npm`, `PATH` klasörleri |
| VS Code ve Insiders | `%LOCALAPPDATA%\Programs`, Program Files klasörleri, `PATH` üzerindeki `code.cmd` komutunun kurulumu |
| Eklentiler ve Klauvie Bridge | `~/.vscode/extensions`, `~/.vscode-insiders/extensions`, `VSCODE_EXTENSIONS`, taşınabilir kurulumun `data\extensions` klasörü |
| Klauvie hook'ları | Kullanıcı klasörleri, `CLAUDE_CONFIG_DIR`, `CODEX_HOME` ve Klauvie'nin oturumlarını gördüğü projeler |

- **Bulunamadı ile belirlenemedi ayrıdır.** `notFound` için bütün yerlerin okunabilmesi gerekir. Erişim reddi, bilinmeyen klasör veya ağdaki bir `PATH` girdisi sonucu `undetermined` yapar. Ekran bunu "Kurulmadı" diye gösteremez.
- **Kaldırılmış uygulama:** `package.json` dosyası olmayan veya VS Code'un `.obsolete` listesindeki eklenti sayılmaz. Eklenti klasörü duruyor ama VS Code bulunamıyorsa sonuç `undetermined` olur.
- **Birden fazla kurulum:** bir yerde bulunması yeter. Bridge için VS Code kurulumlarından biri bile eskiyse sonuç `outdated` olur.
- **Hook:** `absent`, `installed`, `broken` ve `unreadable` ayrı cevaplardır ([HOOK_MANAGEMENT.md](HOOK_MANAGEMENT.md)).

**Güvenlik sınırları:** program başlatılmaz, ağ klasörlerine gidilmez, disk taranmaz. Kimlik dosyası, jeton ve sohbet okunmaz. Arayüze yol gönderilmez; yapılandırma yalnızca kimliğiyle anılır.

**Çalışma biçimi:** arka plan işi ve yoklama yoktur, tarama yalnızca arayüz sorunca yapılır. Aynı anda gelen sorular tek taramayı bekler, sonraki 2 saniyede gelenler aynı sonucu alır. Süre sınırı aşılırsa `timeout` döner; süren tarama bitmeden ikincisi başlamaz.

**Ölçüm (23 Aralık 2026, geliştirme derlemesi, sahibin bilgisayarı):** 3 × 20 taramada ilk tarama 14–19 ms, sonrakilerin ortancası 13–15 ms, en yavaşı 16 ms sürdü. Dosyalar sistem önbelleğindeydi; bilgisayar yeni açıldığında ölçülmedi. Açılışta tarama yapılmadığı için uygulamanın başlangıcı etkilenmez.

**Bilinen sınırlar:** `--extensions-dir` ile açılan ikinci bir VS Code, Klauvie'nin ortamında görünmeyen başka bir `CLAUDE_CONFIG_DIR` ve `PATH` dışındaki özel kurulum dizini bulunmaz. VS Code profilleri aynı eklenti klasörünü paylaşır, bu yüzden bir profilde kapalı olan eklenti de bulunmuş görünür. Aynı adlı başka bir program da "bulundu" sayılır.

## Klauvie Bridge kurulumu

`klauvie-app::bridge_setup` eklentiyi yalnızca kullanıcı pencerede onayladıktan sonra kurar.

- **Paket:** `klauvie-bridge-<sürüm>.vsix`, Klauvie programının yanındaki klasörden gelir. Başka yere bakılmaz ve hiçbir şey indirilmez. Sürüm adın parçasıdır; başka bir sürümden kalan paket kullanılmaz.
- **Kuran:** VS Code'un kendi komut satırı (`code.cmd --install-extension`). Klauvie, VS Code'un klasörüne kendisi yazmaz. Komut yalnızca kurulum programının koyduğu yerdeyse çalıştırılır; `PATH` üzerinde bulunan bir komut çalıştırılmaz.
- **Hangi VS Code:** Stable ve Insiders ayrı değerlendirilir. Yalnızca eklentisi eksik veya eski olanlar pencerede adıyla yazılır ve kurulur. Birinin hatası diğerini engellemez.
- **Sonuç:** VS Code'un yanıtına güvenilmez, eklenti klasörüne yeniden bakılır.
- **Bağlantı:** "Kurulu" ile "bağlı" ayrıdır. Klauvie, açık bir VS Code penceresinden yanıt alınca bağlandığını yazar. Yanıt yoksa pencerenin yeniden yüklenmesi gerektiğini söyler. Güncellemeden sonra açık pencereler eski sürümle çalıştığı için ekran yine yeniden yükleme ister.
- **Kaldırma:** VS Code'un Uzantılar görünümünden.
- **Süre:** bir kurulum en çok 90 saniye beklenir. Aynı anda ikincisi başlamaz.

VS Code 24 Aralık 2026'da gerçek komut satırıyla, ayrı bir kullanıcı klasöründe denendi: ilk kurulum 0,5 sn, eski sürümden güncelleme 4,6 sn sürdü. Komut satırı güncellemeden sonra `.obsolete` listesini ara sıra boş bırakıyor; boş liste "kaldırılan yok" sayılır.

## Bağlantı durumu (Connection status)

Durumu yalnızca Rust hesaplar (`klauvie-app::connection`); arayüzde ikinci bir kural yoktur. Girdiler: onay kaydı, hook dosyası, canlı kontrol.

| Hook ve kontrol | Onay yok | Geçerli onay | Yenilenmesi gereken onay |
| --- | --- | --- | --- |
| Kontrol sürüyor | Kontrol ediliyor | Kontrol ediliyor | Kontrol ediliyor |
| Okunamadı veya sonuç belirsiz | Durum belirlenemedi | Durum belirlenemedi | Durum belirlenemedi |
| Hook yok | Kurulmadı | Bağlantı sorunu | Bağlantı sorunu |
| Hook bozuk | Bağlantı sorunu | Bağlantı sorunu | Bağlantı sorunu |
| Hook var, alıcı yanıt vermiyor | Bağlantı sorunu | Bağlantı sorunu | Bağlantı sorunu |
| Hook var, henüz kontrol edilmedi | Durum belirlenemedi | Kontrol ediliyor | Onay bekliyor |
| Hook var, alıcı yanıt veriyor | İlk etkinlik bekleniyor | Bağlı | Onay bekliyor |
| Gerçek etkinlik görüldü | Onay bekliyor | Bağlı | Onay bekliyor |

- Gerçek bir bağlantı sorunu, yenilenmesi gereken onaydan önce gelir: yeniden onaylamak sorunu çözmez.
- "Bağlı" ile canlı doğrulama ayrıdır. Klauvie yeniden açılınca geçerli onay, sağlam hook ve yanıt veren alıcı "Bağlı" için yeter; `liveVerified` ise bu çalıştırmada gerçek bir olay gelene kadar `false` kalır.
- "Kurulmadı" yalnızca hook'un olmadığı kesinse ve onay yoksa gösterilir.

## Aşamalar

| Aşama | Kapsam | Durum |
| --- | --- | --- |
| KL-015A | İlerleme kaydı, algılama, tek bağlantı durumu, IPC | Uygulandı |
| KL-015B, 1. bölüm | Ekranların ortak kabuğu, `welcome` ve `preferences` ekranları | Uygulandı |
| KL-015B, 2. bölüm | `providers`, `connections` ve `providerApproval` ekranları | Uygulandı |
| KL-015B, 3. bölüm | Son iki ekran, ilk açılışta kurulumun gösterilmesi | Uygulandı |
| KL-015C, 1. bölüm | Kurulumdan hook ekleme ve onarma, bağlantı kaldırırken hook'ları da çıkarma | Uygulandı |
| KL-015C, 2. bölüm | Kurulumdan Klauvie Bridge ekleme ve güncelleme | Uygulandı |
| KL-015C, 3. bölüm | İlk gerçek etkinlikten sonra Klauvie'nin onayı, izlenebilen olaylar, isteğe bağlı deneme mesajı | Uygulandı |
| KL-015D, 1. bölüm | Sadeleşen Entegrasyonlar ekranı, eklenti kurulumu ve kurulumu yeniden başlatma | Uygulandı |
| KL-015D, 2. bölüm | Ayarlar'ın altı bölümü, Entegrasyonlar'ın taşınması | Uygulandı |
| KL-015E | Gerçek uygulamada yalıtılmış verilerle kabul testi: kurulum, sağlayıcılar, bildirimler, Vie, iki dil, dört pencere boyutu, performans | Uygulandı |

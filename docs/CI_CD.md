# Klauvie CI/CD

## CI ne zaman çalışır?

[CI workflow'u](../.github/workflows/ci.yml), `main` hedefli pull request açıldığında, yeniden açıldığında veya yeni commit geldiğinde çalışır. `main` dalına push ve workflow varsayılan dala ulaştıktan sonra **Actions → CI → Run workflow** üzerinden manuel çalıştırma da desteklenir. Dosya yolu filtresi kullanılmadığı için yalnızca belge değiştiren pull request'ler de aynı kontrolleri alır. Bir pull request güncellendiğinde önceki çalıştırma iptal edilir.

## Kontroller

| Kontrol | Amacı | Süre sınırı |
| --- | --- | --- |
| `Rust (windows-latest)` | Windows'ta biçim, Clippy, otomatik test ve optimize derleme | 15 dk |
| `Rust (ubuntu-latest)` | Aynı kontroller; Rust kodunun Linux'ta taşınabilirliği | 15 dk |
| `Desktop UI` | Biçim, lint, tip kontrolü, Vitest, production derlemesi, `check:dist`, Playwright | 15 dk |
| `VS Code bridge` | Tip kontrolü, test ve derleme | 10 dk |
| `Desktop shell (windows-latest)` | `klauvie-desktop` için Clippy, test ve `tauri build --no-bundle` | 30 dk |

İşler birbirinden bağımsız sonuç verir. Bir komut hata koduyla çıkarsa ilgili iş başarısız olur. CI kurulum paketi üretmez.

Her iki runner Rust **1.100.1** ile `rustfmt` ve `clippy` bileşenlerini kullanır. Yerelde depo kökünden aynı sırayla çalıştırmak için PowerShell örneği aşağıdadır.

```powershell
rustup toolchain install 1.100.1 --profile minimal --component rustfmt --component clippy
cargo +1.100.1 fmt --check
cargo +1.100.1 clippy --all-targets --locked -- -D warnings
cargo +1.100.1 test --all-targets --locked
cargo +1.100.1 build --release --locked
```

`--locked`, Cargo'nun `Cargo.lock` dosyasını değiştirmesi gerekirse komutu başarısız kılar. Bağımlılık güncellemelerinde lockfile değişikliğini ilgili pull request'e ekleyin. **Actions → CI → çalıştırma → Rust işi** üzerinden başarısız adımın logunu açabilirsiniz. Pull request'in **Checks** sekmesi de aynı çalıştırmaya bağlantı verir.

Aynı dört Cargo komutunu `spikes/agent-compatibility` dizininde de çalıştırın. Spike bağımsız manifest ve lockfile kullanır.

## Güvenlik ve performans

- PR kaynak kodu standart GitHub-hosted runner üzerinde `pull_request` ile çalışır. Workflow yalnızca `contents: read` izni ister, sır aktarmaz ve checkout kimlik bilgilerini kalıcı tutmaz. Shell adımları sabit komutlar kullanır. Action sürümleri resmî tag'lerle eşleştirilen tam commit SHA değerlerine sabitlenmiştir. [GitHub Actions güvenlik rehberi](https://docs.github.com/en/actions/reference/security/secure-use)
- Ön belleğe yalnızca Cargo registry indeks ve indirilen paket arşivleri girer. Anahtar işletim sistemi, mimari ve workspace ile spike lockfile özetleriyle ayrılır. PR ve manuel çalıştırmalar önbelleği geri yükleyebilir. Workflow yalnızca `main` push'unda, tam eşleşme yoksa ve kalite adımları başarılıysa önbelleği yazar. [GitHub önbellek erişim kuralları](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching)
- Clippy ve test aynı geliştirme profili derleme çıktılarından yararlanabilir. Optimize derleme ayrı profilde yapılır. Zaman aşımı ve eski PR çalışmalarının iptali runner kullanımını sınırlar. Standart GitHub-hosted runner kullanımı herkese açık depolarda ücretsizdir. Gerçek süre ve depolama kullanımı ilk GitHub çalıştırmalarında ölçülmelidir. [GitHub Actions ücretlendirmesi](https://docs.github.com/en/billing/concepts/product-billing/github-actions)

## GitHub'da önerilen manuel ayarlar

1. İlk PR çalıştırmasında **Checks** üzerinden iki Rust işini doğrulayın.
2. `main` için branch protection veya ruleset ile pull request ve **Rust (windows-latest)** ile **Rust (ubuntu-latest)** durum kontrollerini zorunlu kılın. İki kontrol GitHub'da göründükten sonra tam adlarını seçin.
3. Kuruluş politikanızla uyumluysa fork PR çalıştırmalarının onay kuralını ve salt okunur varsayılan workflow izinlerini **Settings → Actions** altında gözden geçirin. [GitHub korumalı dal ayarları](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches)

## Yeni crate veya arayüz ekleme

Yeni Rust crate'ini kök `Cargo.toml` dosyasındaki workspace üyelerine ekleyin. Tauri kabuğu eklenene kadar kök sanal workspace'teki Cargo kontrolleri bütün üyeleri kapsar.

KL-007 ile şu düzen gelir ([DESKTOP.md](DESKTOP.md)):

- Kökte `default-members` tanımlanır ve `klauvie-desktop` bu listeye girmez. Mevcut Windows ve Ubuntu Rust adımları `--workspace` kullanmadığı için değişmeden kalır. Ubuntu işi Tauri derlemez, webkit2gtk gerektirmez. Ubuntu işinde `cargo metadata` ile derlenen paketler listelenir ve `klauvie-desktop` bulunmadığı doğrulanır. `Cargo.lock` tek dosya olarak kalır.
- `klauvie-app` Tauri'den bağımsızdır ve iki işletim sisteminde de mevcut adımlarla test edilir.
- Yeni `frontend` işi `apps/desktop` içinde kendi `package-lock.json` dosyasıyla `npm ci`, lint, tip kontrolü, Vitest ve production derlemesi çalıştırır.
- Yeni Windows `desktop` işi `-p klauvie-desktop` için Clippy ve test çalıştırır, `tauri build --no-bundle` ile derler.

## Yayın adayı iş akışı

[release-candidate.yml](../.github/workflows/release-candidate.yml) yalnızca elle başlar: **Actions → Release candidate → Run workflow**. Temiz bir kopyada bütün kontrolleri çalıştırır, lisans bildirimini denetler ve kurulum paketini derler. Paketi ve `SHA256SUMS.txt` dosyasını çalıştırmanın çıktısı olarak yedi gün saklar.

**Hiçbir şey yayımlamaz.** Etiket veya GitHub Release oluşturmaz, sır istemez, yalnızca okuma izni vardır. Ürettiği pakette Vie'nin sesi ve güncelleme imzası yoktur; bu yüzden yayımlanacak paket bu değildir. Amacı, herkese açık kaynağın tek başına kurulabilir bir Klauvie verdiğini göstermektir.

## Kurulu uygulama denemesi

[installed-app.yml](../.github/workflows/installed-app.yml) yalnızca elle başlar: **Actions → Installed app → Run workflow**. Bir sürüm etiketi ya da bir "Release candidate" çalıştırmasının adresindeki numarayı ister. Paketi GitHub'ın temiz Windows bilgisayarına kurar ve yeni bir kullanıcı gibi dener: yedi adımlı kurulum, hook'lar, onaylar, bildirimler, gerçek VS Code ve gerçek sağlayıcı eklentileriyle "Oturuma git", üstüne kurma ve kaldırma. Ekran görüntülerini yedi gün saklar.

- Hiçbir model çağrılmaz. Claude Code ve Codex, denemenin içindeki küçük bir yerel sunucuyla konuşur; hesap ve sır gerekmez.
- Bilgisayar Windows Server'dır. Windows 10/11, SmartScreen uyarısı, ses ve gerçek plan yüzdeleri burada denenmez.
- Betik kullanıcı profilini değiştirir, bu yüzden GitHub dışında çalışmayı reddeder.

## Bir sürüm nasıl yayımlanır

Yayımlanan paket proje sahibinin bilgisayarında derlenir, çünkü ses kayıtları ve özel anahtar GitHub'a gitmez. Etiket ve yayın her seferinde sahibin açık kararıdır.

**İlk sürümde:** 5. adımdaki betik güncelleme anahtarını da üretir ve açık anahtarı `tauri.conf.json` dosyasına yazar ([UPDATES.md §3](UPDATES.md)). Bu değişiklik, yayından önce bir PR ile `main` dalına girmelidir.

1. Sürümü üç dosyada aynı yapın: `apps/desktop/package.json`, `tauri.conf.json` ve `apps/desktop/src-tauri/Cargo.toml` (iki lock dosyası da değişir). `-beta.1` gibi bir ek deneme kanalı demektir. Klauvie Bridge'in sürümü ayrıdır.
2. `CHANGELOG.md` dosyasını tamamlayın. PR'ı birleştirin ve `main` üzerinde CI'ın yeşil olduğunu görün.
3. O commit için temiz bir kopya açın: `git worktree add ../klauvie-release <commit>`. İki klasörde `npm ci` çalıştırın.
4. `apps/desktop` içinde `npm run check:notices` çalıştırın.
5. Paketi derleyin ve imzalayın. Betik parolayı sorar:

   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -Voices "<kayıtların klasörü>"
   ```

   Betik; sürüm, kanal, ses kayıtları, SHA-256 ve imza birbirini tutmuyorsa durur.
6. Paketi günlük Klauvie'nin olmadığı bir Windows hesabında veya bilgisayarda kurun ve deneyin.
7. GitHub'da `v<sürüm>` etiketiyle **taslak** bir yayın açın. `target/release/bundle/nsis` içindeki dört dosyayı yükleyin. Metin için [şablonu](RELEASE_NOTES_TEMPLATE.md) kullanın. Deneme sürümünde **Set as a pre-release** işaretli olmalıdır.
8. Taslağı yayımlayın. Kurulu kopyalar sürümü bir gün içinde görür.

Hatalı bir sürümü geri çekmek için yayını kaldırın ve daha büyük numaralı bir düzeltme yayımlayın.

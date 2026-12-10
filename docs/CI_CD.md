# Klauvie CI/CD

## CI ne zaman çalışır?

[CI workflow'u](../.github/workflows/ci.yml), `main` hedefli pull request açıldığında, yeniden açıldığında veya yeni commit geldiğinde çalışır. `main` dalına push ve workflow varsayılan dala ulaştıktan sonra **Actions → CI → Run workflow** üzerinden manuel çalıştırma da desteklenir. Dosya yolu filtresi kullanılmadığı için yalnızca belge değiştiren pull request'ler de aynı kontrolleri alır. Bir pull request güncellendiğinde önceki çalıştırma iptal edilir.

## Kontroller

| Kontrol | Amacı |
| --- | --- |
| `Rust (windows-latest)` | Windows'ta biçim, Clippy, otomatik test ve optimize derleme. |
| `Rust (ubuntu-latest)` | Aynı kontrollerle Rust kodunun Linux üzerinde taşınabilirliğini doğrular. |

Her işin 15 dakika sınırı vardır. İşler birbirinden bağımsız sonuç verir. Bir komut hata koduyla çıkarsa ilgili iş başarısız olur. Derleme Windows 10/11 hedefi için ilk CI kontrolüdür. Desteklenen Windows sürümlerinde uygulama ve kurulum uyumluluğu daha sonra ayrıca ölçülür.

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

## Gelecekteki yayın akışı

Yayın pipeline'ını kurulabilir bir Tauri Windows paketi oluştuğunda ve ilk sürümün dağıtım koşulları kararlaştırıldığında ayrı bir workflow olarak ekleyin.

1. SemVer sürümünü ve kullanıcıya dönük changelog'u inceleyin.
2. Yayınlanacak commit için Windows ve Ubuntu CI kontrollerini başarıyla tamamlayın.
3. Windows runner'da installer ve sağlama özeti üretip inceleme için Windows artifact'i olarak saklayın. Kod imzalama için SignPath Foundation uygunluğunu ayrıca değerlendirin.
4. Installer doğrulandıktan sonra açık kullanıcı onayıyla tag ve GitHub Release oluşturun. Yayın için gereken yazma iznini yalnızca yayın işine verin.

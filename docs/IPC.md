# KL-004 · IPC Windows

Hook sağlayıcıdan en çok 1 MiB JSON alır. İletilen metaveri oturum kimliğini, çalışma dizinini ve sınıflandırılmış olay türünü içerir. Claude boş çıktı ve sıfır çıkış kodu alır. Codex, `Stop` dahil `{}` ve sıfır çıkış kodu alır. Her iki çıktı izin kararını sağlayıcıya bırakır.

İletişim için Windows logon SID’sine izin veren korumalı DACL kullanılır. Named Pipe uzak istemcileri reddeder; ilk örnek bayrağı var olan bir adın üzerine bağlanmayı engeller. Sabit logon kapsamlı kilit, iki Klauvie alıcısının aynı kimlik bilgisi girişini sahiplenmesini önler. Olay kanalı her başlangıçta rastgele 128 bit adres kullanır. [Named Pipe erişim hakları](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights) · [CreateNamedPipeW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-createnamedpipew)

Windows Credential Manager’da yalnızca Klauvie’ye ayrılmış ve `Session` kalıcılığında adres ve 256 bit anahtar tutulur. Önceden açık hook süreçleri anahtarı ihtiyaç anında kendi Windows oturumlarından okur. Normal kapanış anahtarı siler. Beklenmedik kapanışta eski adres dinlenmez, yeni alıcı farklı adres ve anahtar üretir. Aynı Windows kullanıcısının aynı logon oturumundaki kötü amaçlı bir süreç anahtara erişebilir. Yönetici ve aynı logon yetkisi güven sınırının dışındadır. [Credential Manager oturum kalıcılığı](https://learn.microsoft.com/en-us/windows/win32/api/wincred/ns-wincred-credentialw)

| Protokol v1 sırası | İçerik |
| --- | --- |
| İstemci → alıcı | Sürüm baytı ve rastgele istemci nonce’u |
| Alıcı → istemci | Rastgele alıcı nonce’u ve BLAKE3 anahtarlı doğrulama etiketi |
| İstemci → alıcı | İstemci doğrulama etiketi, ardından 32 bit big-endian uzunluk, en fazla 4 KiB gözlem ve gövde etiketi |
| Alıcı → istemci | Uygulamanın ACK kodu ve doğrulama etiketi |

İstemci geçerli ACK’i okuyunca bir kapanış baytı gönderir. Alıcı bağlantıyı süre sınırı içinde kapatır.

Karşılıklı doğrulama tamamlanınca alıcı sınırlı gövdeyi okur. Gövde etiketi doğrulanmadan uygulama içeriği ayrıştırılmaz. Etiketler yönü, sürümü ve oturumun nonce’larını kapsar. Bir bağlantı tek mesaj taşır. Alıcı bir bağlantı işler ve işletim sistemi aynı adlı pipe örneklerini sekizle sınırlar. Bu pay, Windows’un kapanan tanıtıcıları serbest bırakması için ayrılmıştır.

`Accepted` olayın RAM’deki Registry’ye kabul edildiğini belirtir. `Duplicate`, `Rejected` ve `Busy` ayrı sonuçlardır. Windows bağlantı doygunluğu ayrıca `Delivery::Busy` döndürür. Kimliği doğrulanmış sağlık isteği `Healthy` döndürür ve olay kaydı oluşturmaz. Gövde gönderimi başlamışken ACK kaybolursa `UnknownDelivery` döner. Gönderim başlamadan süre dolarsa `Timeout` döner. Kalıcı SQLite kayıt ACK’i KL-005 konusudur.

Hook sürecinde Credential Manager ve bağlanma için 150 ms hedefi ve IPC işleminin tamamı için 500 ms bütçe kullanılır. Tokio pipe I/O’su iptal edilebilir. Bloklayan Windows çağrıları kısa ömürlü forwarder’ın ayrı iş parçacığında kalır, ana süreç 500 ms bütçesinde çıkar. Bu süre süreç başlangıcını ve sağlayıcının stdin yazımını içermez. Dolu pipe bağlantı kurulmadan önce bütçe içinde tekrar denenebilir. Mesaj gönderimi tekrar edilmez. Alıcı kapalıysa uygulama başlatılmaz ve disk kuyruğu oluşturulmaz.

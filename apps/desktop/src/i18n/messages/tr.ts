// Turkish catalog. Typed as Record<MessageKey, Message>: a key missing here, or one that does not
// exist in en.ts, fails the build. Placeholders must match en.ts (messages.test.ts checks it).
import type { MessageKey } from '../format';
import type { Message } from '../types';

export const tr: Record<MessageKey, Message> = {
  // ---- common
  'common.retry': 'Yeniden dene',
  'common.showMore': 'Daha fazla göster',
  'common.details': 'Ayrıntılar',
  'common.unknown': 'Bilinmiyor',
  'common.none': 'Yok',
  'common.clearFilter': 'Filtreyi temizle',
  'common.demo': 'Demo',
  'common.experimental': 'Deneysel',
  'common.closeMessage': 'Mesajı kapat',
  'common.closePanel': 'Paneli kapat',
  'common.selectEmpty': 'Seçilebilecek değer yok.',
  'common.selected': '{label} seçildi',
  'common.cancel': 'Vazgeç',
  'common.close': 'Kapat',
  'common.copy': 'Kopyala',
  'common.copied': 'Kopyalandı.',
  'common.copyFailed': 'Kopyalanamadı. Metni seçip kendin kopyala.',
  'count.sessions': { one: '{count} oturum', other: '{count} oturum' },

  // ---- first setup
  'onboarding.label': 'İlk kurulum',
  'onboarding.progress': '{current}. adım, toplam {total}',
  'onboarding.skipAll': 'Kurulumu atla',
  'onboarding.skipStep': 'Şimdilik geç',
  'onboarding.back': 'Geri',
  'onboarding.next': 'Devam et',
  'onboarding.failed': 'Bu adım kaydedilemedi. Yeniden dene.',
  'onboarding.welcome.hello': 'Merhaba,',
  'onboarding.welcome.name': 'ben Vie.',
  'onboarding.welcome.body':
    'Claude Code ve Codex çalışırken ben gözümü onlardan ayırmam. Sana soru sorduklarında ya da işleri incelemeye hazır olduğunda haber veririm.',
  'onboarding.welcome.start': 'Başlayalım',
  'onboarding.welcome.trust': 'Hesap gerekmez. Veriler bu bilgisayarda kalır.',
  'onboarding.welcome.slogan': 'Your little coding buddy.',
  'onboarding.preferences.title': 'Birbirimizi tanıyalım',
  'onboarding.preferences.greeting': 'Memnun oldum, {nickname}!',
  'onboarding.rescan': 'Yeniden tara',
  'onboarding.providers.title': 'Çalışma ortamını keşfedelim',
  'onboarding.providers.body':
    'Klauvie’nin izlemesini istediğin araçları seç. Kurulu olmaları, Klauvie’ye bağlı oldukları anlamına gelmez.',
  'onboarding.providers.choice': 'İzlenecek araçlar',
  'onboarding.providers.scanning': 'Bir bakayım…',
  'onboarding.providers.foundBoth': 'İkisi de burada!',
  'onboarding.providers.foundOne': '{provider} burada!',
  'onboarding.providers.foundNone':
    'Henüz ikisini de bulamadım. Yine de seçebilir ya da bu adımı geçebilirsin.',
  'onboarding.providers.unsure': 'Her yere bakamadım. Kullandıklarını sen seç.',
  'onboarding.providers.unchanged': 'Yeniden baktım, değişen bir şey yok.',
  'onboarding.providers.failed': 'Etrafa bakamadım. Kullandıklarını yine de seçebilirsin.',
  'onboarding.providers.program': 'Program',
  'onboarding.providers.extension': 'VS Code eklentisi',
  'onboarding.providers.hook': 'Klauvie hook’u',
  'onboarding.finding.waiting': 'Bakılıyor…',
  'onboarding.finding.found': 'Bulundu',
  'onboarding.finding.notFound': 'Bulunamadı',
  'onboarding.finding.undetermined': 'Belirlenemedi',
  'onboarding.finding.current': 'Kurulu',
  'onboarding.finding.outdated': 'Eski sürüm',
  'onboarding.finding.missing': 'Kurulu değil',
  'onboarding.finding.installed': 'Eklenmiş',
  'onboarding.finding.absent': 'Eklenmemiş',
  'onboarding.finding.broken': 'Onarım gerekiyor',
  'onboarding.finding.unreadable': 'Okunamadı',
  'onboarding.noProviders.title': 'Henüz bir araç seçmedin',
  'onboarding.noProviders.body':
    'Bu adım, Klauvie’nin izleyeceği araçlara göre hazırlanır. Araçları daha sonra da seçebilirsin.',
  'onboarding.noProviders.choose': 'Araç seç',
  'onboarding.connections.title': 'Bağlantıları hazırlayalım',
  'onboarding.connections.body':
    'Klauvie araçlarından haberi hook ile alır. Hook, aracın kendi ayarlarına eklenen küçük bir kayıttır; bir şey olduğunda Klauvie’ye haber verir.',
  'onboarding.connections.waiting': 'Önce bir araç seç, neye ihtiyacı olduğuna bakayım.',
  'onboarding.connections.missingCount': {
    one: '{count} eksik var, acelesi yok.',
    other: '{count} eksik var, acelesi yok.',
  },
  'onboarding.connections.unsure': 'Her şeye bakamadım. Yeniden deneyebiliriz.',
  'onboarding.connections.allReady': 'Her şey yerli yerinde!',
  'onboarding.connections.failed': 'Bu kez bakamadım. Yeniden tarayalım mı?',
  'onboarding.connections.group.ready': 'Yerinde olanlar',
  'onboarding.connections.group.missing': 'Eksik olanlar',
  'onboarding.connections.group.unknown': 'Kontrol edilemeyenler',
  'bridge.optional': 'İsteğe bağlı',
  'onboarding.connections.detail': 'Teknik ayrıntı',
  'onboarding.connections.hookName': '{provider} hook’u',
  'onboarding.connections.hook.installed':
    'Ayarlara eklenmiş. Çalışıp çalışmadığı ilk gerçek etkinlikte belli olur.',
  'onboarding.connections.hook.absent':
    'Henüz eklenmemiş. Klauvie, {provider} oturumlarından onsuz haber alamaz.',
  'onboarding.connections.hook.broken':
    'Onarılması gerekiyor. O zamana kadar bazı haberler Klauvie’ye ulaşmayabilir.',
  'onboarding.connections.hook.unreadable':
    '{provider} ayarları okunamadı, bu yüzden hook’un durumu bilinmiyor.',
  'onboarding.connections.hook.noProgram':
    '{provider} bu bilgisayarda bulunamadı. Hook, kurulumdan sonra eklenebilir.',
  'onboarding.connections.hook.noSettings':
    '{provider} ayarlarını henüz oluşturmamış. Onu bir kez aç, sonra yeniden tara.',
  'onboarding.connections.hookDetail.claude':
    'Hook eklenirken yalnızca Claude Code’un settings.json dosyası değişir; tek bir proje için bu dosya settings.local.json olur. Dosya zaten varsa aynı klasörde yedeği saklanır. Diğer ayarların ve hook’ların olduğu gibi kalır.',
  'onboarding.connections.hookDetail.codex':
    'Hook eklenirken yalnızca Codex’in hooks.json dosyası değişir. Dosya zaten varsa aynı klasörde yedeği saklanır. Diğer ayarların ve hook’ların olduğu gibi kalır.',
  'bridge.state.current': 'Kurulu. “Oturuma git” doğru VS Code penceresini açabilir.',
  'bridge.state.connected': 'Kurulu ve açık bir VS Code penceresi Klauvie ile konuşuyor.',
  'bridge.state.waiting':
    'Kurulu. VS Code’u açtığında bağlanır; zaten açıksa pencereyi yeniden yükle.',
  'bridge.state.updated':
    'Güncellendi. Açık VS Code pencereleri yeni sürümü yeniden yüklenince kullanır.',
  'bridge.state.noEditor':
    'VS Code’un kurulu olduğu klasör bulunamadı, bu yüzden eklenti buradan eklenemiyor. Klauvie onsuz da izleyebilir.',
  'bridge.state.missing':
    'Bir VS Code eklentisi. “Oturuma git” doğru pencereyi onunla açar. Klauvie onsuz da izleyebilir.',
  'bridge.state.outdated': 'Eski bir sürümü kurulu. “Oturuma git” beklediğin gibi çalışmayabilir.',
  'bridge.state.undetermined':
    'VS Code eklentilerine bakılamadı. Klauvie, Bridge olmadan da izleyebilir.',
  'bridge.detail':
    'Klauvie Bridge, bu bilgisayardan kurulan yerel bir VS Code eklentisidir. Oturumun açık olduğu pencereyi bulur ve sohbet başlıklarını oradan okur.',
  'bridge.reloadDetail':
    'Bir VS Code penceresini yeniden yüklemek için orada Ctrl+Shift+P’ye bas, “Reload Window” yaz ve Enter’a bas. Yeniden yükleme süren işi kesebilir; önce bitmesini bekle.',
  'onboarding.connections.asksFirst': 'Sen onaylamadan hiçbir dosya değişmez.',
  'onboarding.connections.later':
    'Hook’ları sonra Ayarlar’daki Entegrasyonlar’dan da ekleyebilirsin.',
  'onboarding.approval.title': 'İzinler senin elinde',
  'onboarding.approval.body':
    'Araçların senin alanın, bu yüzden neyi duyabileceğime sen karar verirsin. Sen seçmeden hiçbir şey onaylanmaz.',
  'onboarding.approval.provider.title': 'Sağlayıcının onayı',
  'onboarding.approval.provider.claude': 'Klauvie hook’u için ayrı bir onay istemez.',
  'onboarding.approval.provider.codex':
    'Hooks ekranında, yalnızca Klauvie klasöründeki klauvie-hook.exe’yi çalıştıran hook’lara güven. Görünen ad kanıt değildir; emin değilsen güvenme.',
  'onboarding.approval.provider.yours': 'Bu onayı yalnız sen verirsin, Klauvie veremez.',
  'onboarding.approval.activity.title': 'İlk gerçek etkinlik',
  'onboarding.approval.activity.body':
    'Aracınla her zamanki gibi çalış. Klauvie bağlantıyı o anda doğrular.',
  'onboarding.approval.klauvie.title': 'Klauvie onayı',
  'onboarding.approval.klauvie.body':
    'Bağlantı doğrulanınca Klauvie’nin hangi olayları izleyeceğini sen seçersin.',
  'onboarding.approve.action': '{provider} için olayları seç…',
  'integrations.form.title': '{provider} için Klauvie onayı',
  'onboarding.watch.action': 'Neler izlenebilir?',
  'onboarding.watch.title': 'Klauvie neleri izleyebilir?',
  'onboarding.watch.where':
    'VS Code panelindeki oturumlarda, yalnızca senin seçtiklerin izlenir. Terminal oturumları henüz desteklenmiyor.',
  'onboarding.watch.unknown':
    'Klauvie bu araca ait bir ayar klasörü bulamadı. Bulunca olaylar burada listelenir.',
  'onboarding.watch.limits.claude':
    'Kullanım limitleri kapalı gelir. Onayından sonra Ayarlar’daki Entegrasyonlar’dan açabilirsin.',
  'onboarding.watch.limits.codex': 'Plan limitleri, onayından sonra Codex’in kendisinden okunur.',
  'onboarding.watch.gaps.codex':
    'İzin istekleri henüz izlenemiyor. Alt ajanların bittiği haberi bazen gelmeyebilir.',
  'onboarding.verification.title': 'Bağlantılarına bakalım',
  'onboarding.verification.body':
    'Bağlı bir araç Klauvie’ye ulaşabilir ve onayın geçerlidir. Canlı doğrulama, Klauvie açıldığından beri gerçek bir etkinliğin geldiğini gösterir.',
  'onboarding.verification.live': 'Bu açılışta canlı doğrulandı',
  'onboarding.verification.notLive': 'Bu açılışta henüz etkinlik gelmedi',
  'onboarding.verification.review': '{provider} önce hook’a güvenmeni isteyebilir.',
  'onboarding.verification.next.notInstalled':
    'Klauvie’nin hook’u {provider} ayarlarında yok. Ayarlar’daki Entegrasyonlar’dan ekleyebilirsin.',
  'onboarding.verification.next.undetermined':
    'Bağlantının çalışıp çalışmadığı henüz bilinmiyor. Yeniden kontrol et.',
  'onboarding.verification.next.checking': 'Bağlantıya bakılıyor, birkaç saniye sürer.',
  'onboarding.verification.next.waitingForActivity':
    'Hook yerinde. {provider} ile her zamanki gibi çalış; bağlantı ilk gerçek etkinlikte doğrulanır.',
  'onboarding.verification.next.approvalNeeded':
    '{provider} Klauvie’ye ulaşıyor. Sırada senin onayın var: hangi olayların izleneceğini seç.',
  'onboarding.verification.next.approvalLater':
    'Onayın yenilenmeli. Önce {provider} ile her zamanki gibi çalış; ilk gerçek etkinlikten sonra burada seçebilirsin.',
  'onboarding.verification.next.connected':
    '{provider} oturumlarında onayladığın olaylar izleniyor.',
  'onboarding.verification.next.problem':
    'Klauvie şu an {provider} oturumlarından haber alamıyor. Ayarlar’daki Entegrasyonlar’dan onarabilirsin.',
  'onboarding.test.summary': 'Beklemeden denemek ister misin?',
  'onboarding.test.how':
    'Bu mesajı aracının sohbetine kendin yapıştırıp gönder. Klauvie mesaj göndermez.',
  'onboarding.test.message':
    'Bu bir bağlantı denemesi. Dosya okuma, komut çalıştırma; yalnızca “Tamam” yaz.',
  'onboarding.test.copy': 'Mesajı kopyala',
  'onboarding.test.cost':
    'Kullanım hakkından küçük bir pay harcar. Denemek zorunda değilsin: her zamanki çalışman da bağlantıyı doğrular, daha sonra da olur.',
  'onboarding.verification.note.live': 'Seni net duyuyorum!',
  'onboarding.verification.note.connected': 'Bağlıyız. İlk etkinliği bekliyorum.',
  'onboarding.verification.note.almost': 'Az kaldı, acelesi yok.',
  'onboarding.verification.note.missing': 'Henüz duyamıyorum. Sonra da bağlanabiliriz.',
  'onboarding.verification.note.problem': 'Bir yerde kopukluk var.',
  'onboarding.verification.note.unsure': 'Emin olamadım. Bir daha bakalım mı?',
  'onboarding.verification.note.failed': 'Bu kez bakamadım. Yeniden deneyelim mi?',
  'onboarding.celebration.ready.start': 'Birlikte çalışmaya',
  'onboarding.celebration.ready.end': 'hazırız, {nickname}!',
  'onboarding.celebration.almost.start': 'Neredeyse',
  'onboarding.celebration.almost.end': 'hazırız, {nickname}.',
  'onboarding.celebration.tools': 'Araçların',
  'onboarding.celebration.noTools': 'Araç seçilmedi',
  'onboarding.celebration.activity': 'Vie: {activity}',
  'onboarding.celebration.voiceOn': 'Seslendirmeler açık',
  'onboarding.celebration.voiceOff': 'Seslendirmeler kapalı',
  'onboarding.celebration.lead.live': 'Bağlantı canlı. Bir şey olduğunda sana haber veririm.',
  'onboarding.celebration.lead.liveSome':
    'Biri canlı, diğeri eksik. Eksik olanı Ayarlar’daki Entegrasyonlar’dan tamamlayabilirsin.',
  'onboarding.celebration.lead.connected':
    'Bağlantı kuruldu. İlk gerçek etkinlikte canlı olduğunu da göreceğiz.',
  'onboarding.celebration.lead.connectedSome':
    'Biri bağlandı, diğeri eksik. Eksik olanı Ayarlar’daki Entegrasyonlar’dan tamamlayabilirsin.',
  'onboarding.celebration.lead.none':
    'Henüz çalışan bir bağlantı yok, bu yüzden şimdilik haber veremem. Ayarlar’daki Entegrasyonlar’dan tamamlayabilirsin.',
  'onboarding.celebration.lead.noTools':
    'İzleyeceğim bir araç seçmedin, bu yüzden şimdilik haber veremem. Ayarlar’daki Entegrasyonlar’dan bağlayabilirsin.',
  'onboarding.celebration.lead.unreadable':
    'Bağlantıların durumunu okuyamadım. Ayarlar’daki Entegrasyonlar’dan yeniden bakabilirsin.',
  'onboarding.celebration.open': 'Klauvie’yi aç',
  'onboarding.celebration.later': 'Vie ile ilgili her şeyi sonra Ayarlar’dan değiştirebilirsin.',

  // ---- language selector (header)
  'language.label': 'Dil',
  'language.system': 'Sistem',

  // ---- shell
  'nav.main': 'Ana gezinme',
  'nav.sessions': 'Oturumlar',
  'nav.history': 'Geçmiş oturumlar',
  'nav.notifications': 'Bildirimler',
  'nav.settings': 'Ayarlar',
  'nav.unread': {
    one: '{count} okunmamış bildirim',
    other: '{count} okunmamış bildirim',
  },
  'nav.waiting': {
    one: '{count} oturum seni bekliyor',
    other: '{count} oturum seni bekliyor',
  },
  'header.allProviders': 'Tüm sağlayıcılar',
  'header.provider': 'Sağlayıcı',
  'header.monitoring': 'İzleme durumu: ',
  'app.loading': 'Oturumlar yükleniyor',
  'app.waitingAnnouncement': {
    one: '{count} oturum seni bekliyor.',
    other: '{count} oturum seni bekliyor.',
  },

  'chip.starting': 'Başlatılıyor…',
  'chip.shuttingDown': 'Kapanıyor…',
  'chip.notMonitoring': 'İzlenmiyor',
  'chip.recordingStopped': 'Kayıt durdu',
  'chip.noEvents': 'Olay alınamıyor',
  'chip.reconnecting': 'Yeniden bağlanıyor',
  'chip.delayed': 'Gecikmeli',
  'chip.limited': 'Kısıtlı izleme',
  'chip.monitoring': 'İzleniyor',

  // ---- system strip
  'strip.label': 'Sistem durumu',
  'strip.more': {
    one: '{count} sistem durumu daha',
    other: '{count} sistem durumu daha',
  },
  'strip.dismiss': 'Bu bildirimi kapat',
  'strip.goToIntegrations': 'Entegrasyonlara git',
  'strip.startupFailed.title': 'Klauvie başlatılamadı.',
  'strip.startupFailed.body':
    'Yerel veriler açılamadı. Ajanların bundan etkilenmez; yalnızca Klauvie onları şu an izleyemiyor.',
  'strip.ipcUnavailable.title': 'Olay alıcısı başlatılamadı.',
  'strip.ipcUnavailable.body':
    'Bu çalıştırmada ajan olayları alınamıyor. Aşağıdakiler son bilinen durumlardır.',
  'strip.storage.title': 'Yeni olaylar kaydedilemiyor.',
  'strip.storage.body': 'Ajanların çalışmaya devam ediyor; Klauvie yalnızca kayıt tutamıyor.',
  'strip.ipcRetrying.title': 'Ajan olayları alınamıyor.',
  'strip.ipcRetrying.body': 'Yeniden bağlanılıyor (deneme {attempt})…',
  'strip.ipcDisconnected.title': 'Ajan olayları alınamıyor.',
  'strip.ipcDisconnected.body': 'Olay alıcısı bağlı değil.',
  'strip.trust.title': 'Bağlantı onayları okunamadı.',
  'strip.trust.body':
    'Bu çalıştırmada onaylı bağlantı yokmuş gibi davranılıyor. Ajanların bundan etkilenmez.',
  'strip.pending.title': {
    one: '{count} bekleyen bildirimin var.',
    other: '{count} bekleyen bildirimin var.',
  },
  'strip.update.title': 'Klauvie {version} çıktı.',
  'strip.update.show': 'Güncellemeyi gör',
  'strip.load.title': 'Panel verileri alınamadı.',
  'strip.load.body': 'Ajanların bundan etkilenmez. Yeniden deneyebilirsin.',
  'strip.stale.title': 'Panel güncellenemedi.',
  'strip.stale.body': 'Son alınan görünüm gösteriliyor.',

  // ---- session status
  'status.permission': 'İzin bekliyor',
  'status.question': 'Yanıtını bekliyor',
  'status.attention': 'İlgini bekliyor',
  'status.review': 'İncelemeye hazır',
  'status.agents': 'Alt ajanlar çalışıyor',
  'status.tasks': 'Arka planda iş sürüyor',
  'status.activity': 'Son etkinlik',
  'status.stopped': 'Durduruldu',
  'status.quiet': 'Bir süredir sinyal yok',
  'status.unknown': 'Durum bilinmiyor',
  'status.ended': 'Oturum sona erdi',
  'status.activityWith': 'Son etkinlik: {activity}',
  'status.srLastKnown': ', son bilinen',
  'status.srUnread': ', okunmamış bildirim var',

  'activity.fileRead': 'Dosya okuma',
  'activity.fileEdit': 'Dosya düzenleme',
  'activity.commandExecution': 'Komut',
  'activity.search': 'Arama',
  'activity.toolActivity': 'Araç kullanımı',
  'activity.other': 'Diğer etkinlik',
  'activityInline.fileRead': 'dosya okuma',
  'activityInline.fileEdit': 'dosya düzenleme',
  'activityInline.commandExecution': 'komut',
  'activityInline.search': 'arama',
  'activityInline.toolActivity': 'araç kullanımı',
  'activityInline.other': 'diğer etkinlik',

  'sentence.permission': 'Ajan devam etmek için senin iznini bekliyor.',
  'sentence.question': 'Ajan sana bir soru sordu ve yanıtını bekliyor.',
  'sentence.questionBackground':
    'Ajan sana bir soru sordu. Arka planda başlattığı iş hâlâ sürüyor.',
  'sentence.attention': 'Ajan senin ilgini bekliyor.',
  'sentence.review':
    'Ajan durdu; sonucu gözden geçirebilirsin. Bu, görevin başarıyla bittiği anlamına gelmez.',
  'sentence.agents':
    'Ana yanıt durdu ama alt ajanları hâlâ çalışıyor. Henüz incelemeye hazır değil.',
  'sentence.tasks':
    'Ana yanıt durdu ama arka planda başlattığı iş hâlâ sürüyor. Henüz incelemeye hazır değil.',
  'sentence.activity':
    'Bu oturumda en son bir etkinlik görüldü. Ajanın şu an çalıştığını göstermez.',
  'sentence.activityKnown':
    'Bu oturumda en son {activity} görüldü. Ajanın şu an çalıştığını göstermez.',
  'sentence.stopped': 'Bu tur bitmeden durduruldu. Açık bir sorusu veya izin isteği varsa kapandı.',
  'sentence.stoppedAgents':
    'Bu tur bitmeden durduruldu. Alt ajanlarının bittiğine dair bir bilgi gelmedi.',
  'sentence.quiet':
    'En az 30 dakikadır hiçbir olay gelmedi. Bu, görevin bittiği anlamına gelmez; yeni bir olay gelince durum güncellenir.',
  'sentence.quietAgents':
    'Alt ajanlar çalışıyor görünüyordu ama en az 30 dakikadır hiçbir olay gelmedi. Klauvie bitip bitmediklerini bilmiyor.',
  'sentence.unknown':
    'Klauvie bu oturumun durumunu bilmiyor. Desteklenen bir olay geldiğinde güncellenir.',
  'sentence.ended': 'Bu oturum sona erdi. Yeni olay beklenmiyor.',

  'lastKnown.permission': 'Yeniden başlatmadan önce: izin bekliyordu',
  'lastKnown.question': 'Yeniden başlatmadan önce: yanıtını bekliyordu',
  'lastKnown.attention': 'Yeniden başlatmadan önce: ilgini bekliyordu',
  'lastKnown.review': 'Yeniden başlatmadan önce: incelemeye hazırdı',
  'lastKnown.activity': 'Yeniden başlatmadan önce: etkinlik görülmüştü',
  'lastKnown.agents': 'Yeniden başlatmadan önce: alt ajanlar çalışıyordu',
  'lastKnown.tasks': 'Yeniden başlatmadan önce: arka planda iş sürüyordu',

  'lastKnown.stopped': 'Yeniden başlatmadan önce: durdurulmuştu',

  'kind.permission': 'İzin isteği',
  'kind.question': 'Soru',
  'kind.attention': 'İlgi isteği',
  'kind.review': 'İncelemeye hazır',
  'kind.activity': 'Etkinlik',
  'kind.agents': 'Alt ajanlar',
  'kind.tasks': 'Arka plan işi',
  'kind.stopped': 'Bildirim',
  'kind.quiet': 'Bildirim',
  'kind.unknown': 'Bildirim',
  'kind.ended': 'Bildirim',

  // ---- running agents (subagents and other background agents of a session)
  'agents.count': { one: '{count} alt ajan çalışıyor', other: '{count} alt ajan çalışıyor' },
  'agents.listLabel': 'Çalışan alt ajanlar',
  'agents.lastListLabel': 'Son bildirilen alt ajanlar',
  'agents.toggle': { one: '{count} alt ajan', other: '{count} alt ajan' },
  'agents.kind.subagent': 'Alt ajan',
  'agents.kind.workflow': 'İş akışı',
  'agents.kind.teammate': 'Takım arkadaşı',
  'agents.kind.cloudSession': 'Bulut oturumu',

  // ---- sections

  // ---- time
  'time.agoSeconds': '{n} sn önce',
  'time.agoMinutes': '{n} dk önce',
  'time.agoHours': '{n} sa önce',
  'time.yesterday': 'dün {time}',
  'time.dayAt': '{day} {time}',
  'time.seconds': '{n} sn',
  'time.minutes': '{n} dk',
  'time.hours': '{n} sa',
  'time.hoursMinutes': '{hours} sa {minutes} dk',
  'time.days': '{n} gün',
  'time.daysHours': '{days} gün {hours} sa',
  'time.inState': 'Bu durumda geçen süre · başlangıç {start}',
  'time.lastEventAgo': 'son olay {when}',

  // ---- dashboard
  'dash.empty.title': 'Henüz oturum yok.',
  'dash.empty.body': "Claude Code veya Codex'te ilk olay geldiğinde oturum burada görünecek.",
  'dash.empty.action': 'Entegrasyonları kontrol et',
  'dash.filtered.title': 'Bu filtreyle eşleşen oturum yok.',
  'dash.current.heading': 'Açık oturumlar',
  'dash.groupsLabel': 'Projelere göre oturumlar',
  'dash.idle.title': 'Şu an açık oturum yok.',
  'dash.idle.body':
    'Bir Claude Code veya Codex oturumu ilk olayını gönderdiğinde burada görünür. Biten oturumlar Geçmiş oturumlar’a taşınır.',
  'dash.idle.action': 'Geçmiş oturumları aç',
  'dash.lastKnown.heading': 'Son görülen',
  'dash.lastKnown.description':
    'Klauvie yeniden başlatıldı. Bu oturumlardan henüz yeni olay gelmedi; durumları değişmiş olabilir.',
  // ---- plan limitleri
  'limits.label': 'Plan limitleri',
  'limits.provider': '{provider} limitleri',
  'limits.account': 'Hesap {n}',
  'limits.period.week': 'Haftalık',
  'limits.period.days': '{n} günlük',
  'limits.period.hours': '{n} saatlik',
  'limits.period.minutes': '{n} dakikalık',
  'limits.left': '{percent} kaldı',
  'limits.sentence': '{period} limit: {left} kaldı',
  'limits.resets': '{time} sonra yenilenir',
  'limits.resetsAt': 'Yenilenme: {date}',
  'limits.ended': 'Dönem bitti, yeni değer bekleniyor',
  'limits.readAt': '{when} okundu',
  'limits.lastKnown': 'Son bilinen, {when}',
  'limits.gap.waiting': 'Henüz değer yok. Klauvie bunları {provider} etkinliğinden sonra okur.',
  'limits.gap.waitingTerminal':
    'Henüz değer yok. Klauvie şu an bunları yalnızca terminal oturumlarından alıyor.',
  'limits.gap.notConnected': 'Klauvie henüz {provider} limitlerini okumuyor.',
  'limits.gap.notApproved': 'Bu bağlantı Klauvie’de henüz onaylı değil.',
  'limits.gap.notInstalled': '{provider} programı bu bilgisayarda bulunamadı.',
  'limits.gap.noPlan': '{provider} şu an plan limiti olmayan bir hesapla açık.',
  'limits.gap.failed': 'Son okuma başarısız oldu. Klauvie yeni etkinlikten sonra tekrar dener.',
  'limits.openIntegrations': 'Entegrasyonları aç',
  'limits.notice.warning': '{provider} limiti azalıyor',
  'limits.notice.reached': '{provider} limiti doldu',
  'limits.notice.renewed': '{provider} limiti yenilendi',
  'limits.toast': '{title}. {detail}',
  'project.namesake': '{name} ({number})',
  'project.unknown': 'Bilinmeyen çalışma alanı',

  // ---- session history
  'history.description':
    'Biten oturumlar ve durumu hiç bilinmeyen eski oturumlar. Buradan silmek kalıcıdır; açık oturumlar asla silinmez.',
  'history.search.label': 'Geçmiş oturumlarda ara',
  'history.search.placeholder': 'Proje ve oturum ara',
  'history.search.clear': 'Aramayı temizle',
  'history.noMatch': 'Aramayla eşleşen oturum yok.',
  'history.empty.title': 'Geçmişte oturum yok.',
  'history.empty.body': 'Biten oturumlar silinene ya da saklama süresi dolana kadar burada kalır.',
  'history.clearAll': 'Geçmişi temizle',
  'history.confirmAll.title': 'Tüm geçmiş temizlensin mi?',
  'history.confirmAll.body':
    'Biten tüm oturumlar ve bildirimleri bu bilgisayardan silinir. Açık oturumlar kalır. Bu geri alınamaz.',
  'history.confirmOne.title': '{name} silinsin mi?',
  'history.confirmOne.body':
    'Bu oturum ve bildirimleri bu bilgisayardan silinir. Bu geri alınamaz.',
  'history.confirmOne.action': 'Sil',
  'history.toast.deleted': { one: '{count} oturum silindi.', other: '{count} oturum silindi.' },
  'history.toast.kept': 'Hiçbir şey silinmedi: bu oturum hâlâ izleniyor.',
  'history.toast.nothing': 'Silinecek biten oturum yok.',
  'history.toast.partial': 'Bazı oturumlar hâlâ duruyor. Birazdan yeniden dene.',

  // ---- Vie's desk
  'desk.empty': 'Masa boş, okunmamış not yok.',
  'desk.greeting': 'Hey {nickname}! Bunlara bir bakalım mı?',
  'desk.notes': "Vie'nin notları: okunmamış bildirimler",
  'desk.summaryWaiting': { one: '{count} oturum', other: '{count} oturum' },
  'desk.summaryWaitingRest': { one: 'seni bekliyor', other: 'seni bekliyor' },
  'desk.summaryReview': { one: '{count} oturum', other: '{count} oturum' },
  'desk.summaryReviewRest': { one: 'incelemeye hazır', other: 'incelemeye hazır' },
  'desk.more': { one: '+{count} not daha', other: '+{count} not daha' },
  'desk.moreAtLeast': { one: 'En az {count} not daha', other: 'En az {count} not daha' },
  'desk.noteLabel': '{summary}. {provider}. Ayrıntıyı aç',
  'vie.says.permission': 'İznini bekliyor. Karar senin.',
  'vie.says.question': 'Sana bir sorusu var.',
  'vie.says.attention': 'Senin ilgini bekliyor.',
  'vie.says.review': 'Durdu. Bir göz atar mısın?',
  'vie.assurance': 'Ben hiçbir şeye dokunmadım.',

  // ---- bildirim içeriği: sağlayıcının kendi metni geldiği gibi gösterilir, çevrilmez
  'content.questions.waiting': {
    one: 'Yanıtını bekleyen soru',
    other: 'Yanıtını bekleyen {count} soru',
  },
  'content.questions.past': { one: 'Sorduğu soru', other: 'Sorduğu {count} soru' },
  'content.questions.lastKnown': {
    one: 'Yeniden başlatmadan önce sorulan soru',
    other: 'Yeniden başlatmadan önce sorulan {count} soru',
  },
  'content.permission.waiting': 'Beklediği izin',
  'content.permission.past': 'İstediği izin',
  'content.permission.lastKnown': 'Yeniden başlatmadan önce istenen izin',
  'content.moreQuestions': { one: '+{count} soru daha', other: '+{count} soru daha' },
  'content.options': 'Seçenekler',
  'content.multiSelect': 'Birden fazla seçilebilir',
  'content.singleSelect': 'Tek seçenek seçilebilir',
  'content.truncated': 'Kısaltıldı. Klauvie uzun içeriğin yalnızca sınırlı bir bölümünü saklar.',
  'content.readOnly': 'Yalnızca bilgi için. Klauvie hiçbir şeye yanıt vermez, onay vermez.',
  'content.field.tool': 'Araç',
  'content.field.operation': 'İşlem',
  'content.field.program': 'Program',
  'content.field.target': 'Dosya',
  'content.field.detail': 'Açıklama',
  'content.operation.command': 'Komut çalıştırma',
  'content.operation.fileEdit': 'Dosya düzenleme',
  'content.operation.fileRead': 'Dosya okuma',
  'content.operation.search': 'Dosyalarda arama',
  'content.operation.other': 'Diğer işlem',

  // ---- session card
  'card.meta': '{provider} · {session}',
  'session.number': 'Oturum {number}',
  'session.unnumbered': 'Oturum',
  'card.unread': { one: 'okunmamış not', other: '{count} okunmamış not' },
  'card.openFolder': 'Klasörü aç: {title}',
  'card.options': '{title} için seçenekler',
  'menu.details': 'Ayrıntılar',
  'menu.notifications': 'Bu oturumun bildirimleri',
  'menu.rename': 'Yeniden adlandır',
  'menu.hide': 'Oturumu temizle',
  'menu.forget': 'Geçmişten sil',
  'rename.title': 'Oturumu yeniden adlandır',
  'rename.label': 'Ad',
  'rename.hint': 'Boş bırakırsan yine “{fallback}” görünür. Bu adı yalnızca sen görürsün.',
  'rename.save': 'Kaydet',
  'toast.approved': 'Bağlantı onaylandı.',
  'toast.revoked': 'Bağlantı kaldırıldı.',
  'toast.repaired': 'Hook ayarları güncellendi.',
  'toast.limitsOn': 'Klauvie artık plan limitlerini okuyor.',
  'toast.limitsPluginOn': 'Eklenti eklendi. Limitler, Claude’un bir sonraki yeni sohbetinde gelir.',
  'toast.limitsOff': 'Klauvie artık plan limitlerini okumuyor.',
  'toast.hidden': 'Oturum listeden kaldırıldı. Yeni bir hareket olursa geri gelir.',
  'surface.vsCodePanel': 'VS Code paneli',
  'surface.cli': 'CLI',

  // ---- detail panel
  'drawer.status': 'Durum',
  'drawer.freshQuestion': 'Bu durum ne kadar güncel?',
  'drawer.fresh.liveVerified.lead': 'Bu çalıştırmada doğrulandı.',
  'drawer.fresh.liveVerified.body':
    'Son olay bu çalıştırmada alındı ve doğrulanan bir kurala uydu. Bu, ajanın şu an çalıştığını garanti etmez; yalnız son olayın güvenilir olduğunu söyler.',
  'drawer.fresh.lastKnown.lead': 'Son bilinen.',
  'drawer.fresh.lastKnown.body':
    'Bu bilgi önceki çalıştırmadan, yerel kayıttan geldi. Klauvie yeniden başladığından beri bu oturumdan yeni olay alınmadı; ajanın durumu değişmiş olabilir. Yeni ve doğrulanmış bir olay geldiğinde kart canlı bölüme taşınır.',
  'drawer.fresh.liveVerified.short': 'Bu çalıştırmada doğrulandı',
  'drawer.fresh.lastKnown.short': 'Son bilinen · önceki çalıştırmadan',
  'drawer.time.waiting': '{duration} · başlangıç {start}',
  'drawer.time.since': 'Başlangıç {start}',
  'drawer.time.lastEvent': 'Son olay {when}',
  'drawer.lastKnownBanner.lead': 'Son bilinen',
  'drawer.lastKnownBanner.rest': ' · yeniden başlatmadan beri yeni olay yok.',
  'drawer.notes': "Vie'nin notu",
  'drawer.explainQuestion': 'Kapat ne yapar?',
  'drawer.explainRest':
    "yalnızca bildirimi kapatır; hiçbir şeye yanıt vermez, ajanın durumunu değiştirmez. Bu paneli açınca notlar okundu sayılır. Bildirimler'den yeniden okunmadı yapabilirsin.",
  'drawer.noOpen': 'Bu oturum için açık bildirim yok.',
  'drawer.hint': "Kapattığın notlar Kapatılanlar'a geçer. Ajan etkilenmez.",
  'drawer.dismissed': 'Kapatılanlar',
  'drawer.dismiss': 'Kapat',
  'drawer.noteUnread': 'okunmadı',
  'drawer.noteRead': 'okundu {when}',
  'drawer.noteDismissed': 'kapatıldı {when}',
  'drawer.goToSession': 'Oturuma git',
  'drawer.goHint': 'Bu sohbeti VS Code penceresinde gösterir. Mesaj göndermez.',
  'drawer.goBusy': 'Sohbet VS Code’da aranıyor…',
  'drawer.openFolder': 'Klasörü aç',

  // ---- integrations
  'integrations.loadFailed': 'Entegrasyonlar okunamadı.',
  'integrations.trustLoadFailed.title': 'Bağlantı onayları okunamadı.',
  'integrations.trustLoadFailed.body': 'Bu çalıştırmada onaylı bağlantı yokmuş gibi davranılıyor.',
  'integrations.lead':
    'Klauvie bir yapılandırmanın olaylarından ancak sen onaylarsan durum ve bildirim üretir. Hook dosyaları yalnızca sen ayrıca onaylarsan değişir.',
  'integrations.check': 'Bağlantıyı kontrol et',
  'integrations.recheck': 'Yeniden kontrol et',
  'integrations.cancel': 'Vazgeç',
  'integrations.notFound': 'Bu bilgisayarda {provider} yapılandırması bulunamadı.',
  'integrations.unreadable':
    '{provider} yapılandırma klasörü okunamadı; Klauvie durumunu belirleyemiyor.',
  'integrations.installed.both': 'Program ve VS Code eklentisi kurulu',
  'integrations.installed.program': 'Program kurulu',
  'integrations.installed.extension': 'VS Code eklentisi kurulu',
  'integrations.installed.none': 'Bu bilgisayarda bulunamadı',
  'integrations.installed.unknown': 'Kurulu olup olmadığı anlaşılamadı',
  'integrations.state.notInstalled': 'Kurulmadı',
  'integrations.state.undetermined': 'Durum belirlenemedi',
  'integrations.state.waitingForActivity': 'İlk etkinlik bekleniyor',
  'integrations.state.checking': 'Kontrol ediliyor',
  'integrations.state.approvalNeeded': 'Onay bekliyor',
  'integrations.state.connected': 'Bağlı',
  'integrations.state.problem': 'Bağlantı sorunu',
  'integrations.stateHint.notInstalled':
    'Bu yapılandırmada Klauvie hook’u yok; Klauvie onu izlemiyor.',
  'integrations.stateHint.undetermined':
    'Klauvie bu bağlantının çalışıp çalışmadığını henüz bilmiyor. Bağlantıyı kontrol et.',
  'integrations.stateHint.waitingForActivity':
    'Hook yerinde. Panelde bir sohbet yanıtını bitirdiğinde Klauvie bağlantıyı doğrular; sonra onayını verirsin.',
  'integrations.stateHint.checking': 'Hook ayarı okunuyor. Birkaç saniye sürer.',
  'integrations.stateHint.approvalNeeded':
    'Hook Klauvie’ye ulaşıyor. Klauvie’nin hangi olaylardan durum ve bildirim üreteceğini seçmek için bağlan.',
  'integrations.stateHint.connected': 'Klauvie bu yapılandırmada onayladığın olayları izliyor.',
  'integrations.stateHint.problem':
    'Klauvie şu an bu yapılandırmadan olay alamıyor. Verdiğin onaylar silinmedi.',
  'integrations.stateHint.reapproval':
    'Onay artık bu yapılandırmaya veya güncel sözleşmeye uymuyor; hiçbir şey izlenmiyor. Sürdürmek için yeniden onayla.',
  'integrations.facts.surface': 'Desteklenen yüzey',
  'integrations.facts.allowed': 'İzin verilebilecek olaylar',
  'integrations.declared': '{surface} (beyan)',
  'integrations.action.connect': 'Bağlan…',
  'integrations.action.reapprove': 'Yeniden onayla…',
  'integrations.permissions.title': 'İzin verilen olaylar',
  'integrations.permissions.none': 'Şu an izin verilen olay yok.',
  'integrations.permissions.change': 'İzinleri değiştir…',
  'integrations.permissions.verifyFirst':
    'İzinleri değiştirmek için önce panelde bir sohbet yanıtını bitirsin, sonra yeniden kontrol et.',
  'integrations.addable': 'İzlemediğin olaylar: {events}.',
  'integrations.timeLimit':
    'Hook’lar eski süre sınırıyla çalışıyor. Bilgisayar yoğunken bir olay kaçabilir. Süreyi yenilersen Codex hook onayını yeniden ister.',
  'integrations.action.renewTimeLimit': 'Süreyi yenile…',
  'integrations.action.repair': 'Onar…',
  'integrations.action.addHook': 'Hook’u ekle…',
  'bridge.add': 'VS Code’a ekle…',
  'bridge.update': 'Güncelle…',
  'bridge.looking': 'VS Code eklentilerine bakılıyor…',
  'bridge.lookAgain': 'Yeniden bak',
  'bridge.reloadHow': 'Pencere nasıl yeniden yüklenir?',
  'bridge.setup.title': 'Klauvie Bridge’i VS Code’a ekle',
  'bridge.setup.updateTitle': 'Klauvie Bridge’i güncelle',
  'bridge.setup.body':
    'Klauvie Bridge, Klauvie’nin kendi küçük eklentisidir. “Oturuma git” doğru pencereyi ve sohbeti onunla açar.',
  'bridge.setup.where': 'Ekleneceği yer: {editors}',
  'bridge.setup.source':
    'Eklenti bu bilgisayardaki Klauvie klasöründen gelir. Klauvie internetten bir şey indirmez.',
  'bridge.setup.reload':
    'Şu an açık olan VS Code pencerelerini sonra yeniden yüklemen gerekebilir.',
  'bridge.setup.reloadUpdate':
    'Şu an açık olan VS Code pencereleri, sen yeniden yükleyene kadar eski sürümle çalışır.',
  'bridge.setup.technical':
    'klauvie.klauvie-bridge eklentisini VS Code’un kendi komut satırı kurar. Sonradan kaldırmak için VS Code’daki Uzantılar görünümünü kullan.',
  'bridge.setup.confirm': 'Eklentiyi ekle',
  'bridge.setup.updateConfirm': 'Eklentiyi güncelle',
  'bridge.setup.busy': 'VS Code çalışıyor…',
  'integrations.setup.title': 'Hook ayarlarını güncelle',
  'integrations.setup.body':
    'Klauvie, tek bir {provider} ayar dosyasına küçük bir kayıt ekleyecek. {provider} bir şey olduğunda bu kayıtla Klauvie’ye haber verir.',
  'integrations.setup.removeBody':
    'Klauvie’nin kendi kayıtları {provider} ayar dosyasından çıkarılır ve izleme onayın geri alınır. Yeni olaylar durum veya bildirim üretmez. Geçmiş kayıtlar ve açık bildirimler kalır.',
  'integrations.setup.limitsStay': 'Plan limitleri açık kalır. Onları ayrıca kapatabilirsin.',
  'integrations.setup.technical': 'Teknik ayrıntı',
  'integrations.setup.added': 'Eklenecek hook’lar: {events}',
  'integrations.setup.updated': 'Yenilenecek hook’lar: {events}',
  'integrations.setup.removed': 'Kaldırılacak hook’lar: {events}',
  'integrations.setup.backup':
    'Dosyanın yedeği aynı klasörde saklanır. Diğer ayarlara ve hook’lara dokunulmaz.',
  'integrations.setup.newFile': 'Dosya henüz yok, oluşturulacak.',
  'integrations.setup.codexReview':
    'Codex, değişen hook’lar için güven onayını yeniden ister. O onayı Codex’te sen verirsin.',
  'integrations.setup.approvals': 'Klauvie’de verdiğin onaylar değişmez.',
  'integrations.setup.confirm': 'Dosyayı güncelle',
  'integrations.limits.plugin': 'Claude kullanım limitleri',
  'integrations.limits.plugin.notInstalled':
    'Claude Code her yanıttan sonra 5 saatlik ve haftalık limitini Klauvie’ye bildirebilir; VS Code’da da, terminalde de. Klauvie kimlik bilgilerini görmez ve saklamaz. Claude Code güncellemeleri bu özelliği etkileyebilir.',
  'integrations.limits.plugin.installed':
    'Klauvie limitleri Claude Code’un yanıtlarından alıyor. Açık sohbetlerde, sohbeti yeniden açınca başlar.',
  'integrations.limits.plugin.outdated':
    'Eklenti eski ya da Klauvie’nin yeri değişmiş, bu yüzden limitler gelmeyebilir. Yenilersen düzelir.',
  'integrations.limits.plugin.unreadable':
    'Eklentinin yerinde Klauvie’nin tanımadığı bir şey var ya da okunamıyor. Klauvie ona dokunmaz.',
  'integrations.limits.pluginInstall': 'Limitleri aç…',
  'integrations.limits.pluginRenew': 'Eklentiyi yenile…',
  'integrations.limits.pluginRemove': 'Limitleri kapat…',
  'integrations.limits.pluginInstallTitle': 'Claude kullanım limitlerini aç',
  'integrations.limits.pluginHow':
    'Klauvie, Claude Code’a küçük bir eklenti ekler. Claude yanıt verdikçe eklenti, kalan 5 saatlik ve haftalık limitini bu bilgisayardaki Klauvie’ye iletir.',
  'integrations.limits.pluginPrivacy':
    'Claude’a istek ya da mesaj göndermez. Sohbetlerini ve kimlik bilgilerini okumaz.',
  'integrations.limits.pluginWhen':
    'Claude Code 2.1.287 veya üstü gerekir. Yeni sohbetlerde çalışır; açık bir sohbette, onu yeniden açınca başlar.',
  'integrations.limits.pluginExperimental':
    'Bu özellik deneysel. Bir Claude Code güncellemesinden sonra limitler görünmeyebilir. İstediğin zaman buradan kapatabilirsin.',
  'integrations.limits.pluginConfirm': 'Eklentiyi ekle',
  'integrations.limits.pluginRemoveTitle': 'Claude kullanım limitlerini kapat',
  'integrations.limits.pluginRemoveBody': 'Klauvie’nin Claude Code’a eklediği eklenti silinir.',
  'integrations.limits.pluginRemoveWhen':
    'Açık sohbetler, yeniden açılana kadar limit iletmeyi sürdürebilir. Diğer ayarların ve onayların değişmez.',
  'integrations.limits.pluginRemoveConfirm': 'Eklentiyi kaldır',
  'integrations.limits.account': 'Hesabından plan limitleri',
  'integrations.limits.accountOff':
    'Klauvie, Claude planından ne kadar kaldığını gösterebilir. VS Code’da ya da terminalde sohbet etmen fark etmez.',
  'integrations.limits.accountOn':
    'Klauvie, Claude kullanıldıkça ne kadar limitin kaldığını hesabına soruyor; en sık 5 dakikada bir.',
  'integrations.limits.accountStart': 'Limitleri oku…',
  'integrations.limits.accountStop': 'Limitleri okumayı bırak',
  'integrations.limits.accountTitle': 'Claude plan limitlerini oku',
  'integrations.limits.accountConfirm': 'Okumaya başla',
  'integrations.limits.accountHow':
    'Klauvie, bilgisayarındaki Claude programını kısa süreliğine açar ve yalnızca limitlerini sorar. Claude’a mesaj göndermez, sohbetlerine dokunmaz. Oturum bilgilerini Claude’un kendi programı kullanır, Klauvie görmez.',
  'integrations.limits.accountWhen':
    'Şimdi bir kez, sonra yalnızca Claude kullanıldıkça ve en sık 5 dakikada bir sorar. İstediğin an buradan durdurabilirsin.',
  'integrations.limits.accountExperimental':
    'Claude bu sorguyu deneysel sayıyor. Değişirse Klauvie güncellenene kadar limitler görünmeyebilir.',
  'integrations.limits.terminal': 'Terminalden plan limitleri',
  'integrations.limits.notInstalled':
    'Claude’un durum satırı limitleri bildirebilir, ama yalnızca terminal oturumlarında.',
  'integrations.limits.installed':
    'Klauvie limitleri terminaldeki Claude oturumlarının durum satırından alıyor.',
  'integrations.limits.outdated':
    'Kurulumdan sonra Klauvie’nin yeri değişmiş, bu yüzden limitler gelmiyor. Yeniden okumak için onar.',
  'integrations.limits.unreadable':
    'Claude’un durum satırı ayarı elle değiştirilmiş ya da okunamıyor. Klauvie ona dokunmaz.',
  'integrations.limits.install': 'Terminal için kur…',
  'integrations.limits.repair': 'Terminal için onar…',
  'integrations.limits.remove': 'Terminalden kaldır…',
  'integrations.limits.installTitle': 'Plan limitlerini terminalden oku',
  'integrations.limits.installBody':
    'Claude’un durum satırı, kalan plan limitini ve oturum adını bu bilgisayardaki Klauvie’ye iletecek.',
  'integrations.limits.removeTitle': 'Plan limitlerini terminalden okumayı bırak',
  'integrations.limits.removeBody':
    'Claude’un durum satırından Klauvie’nin eklediği bölüm kaldırılacak.',
  'integrations.limits.ownKept': 'Kendi durum satırın çalışmaya devam eder ve aynı görünür.',
  'integrations.limits.ownRestored': 'Kendi durum satırın eskiden olduğu gibi geri gelir.',
  'integrations.remove.ask': 'Bağlantıyı kaldır…',
  'integrations.remove.group': 'Bağlantıyı kaldır',
  'integrations.remove.confirm': 'Bağlantıyı kaldır',
  'integrations.remove.body':
    'Bu yalnızca Klauvie’nin bu yapılandırmayı izleme onayını kaldırır. Yeni olaylar durum veya bildirim üretmez; geçmiş kayıtlar ve açık bildirimler kalır. Hook dosyalarına dokunulmaz.',
  'integrations.others': 'Projeye özel yapılandırmalar',
  'integrations.restart.title': 'İlk kurulum',
  'integrations.restart.body':
    'Kurulum adımlarından yeniden geçersin. Bağlantı onayların, hook ayarların, oturum geçmişin ve tercihlerin olduğu gibi kalır.',
  'integrations.restart.action': 'Kurulumu yeniden başlat',
  'integrations.advanced': 'Gelişmiş ayrıntılar',
  'integrations.detail.directory': 'Klasör',
  'integrations.detail.scope': 'Kapsam',
  'integrations.detail.id': 'Yapılandırma',
  'integrations.detail.check': 'Son kontrol',
  'integrations.detail.notFound': 'Bu bilgisayarda bulunamadı.',
  'integrations.detail.firstEvent': 'Panel olayı',
  'integrations.detail.firstEventBody':
    'Hook ve Klauvie alıcısı yanıt veriyor, ama bu çalıştırmada henüz panel olayı gelmedi. Bir sonraki biten turdan sonra doğrulanır.',
  'integrations.detail.approval': 'Onay',
  'integrations.detail.approvedAt': '{when} · sözleşme sürümü {version}',
  'integrations.detail.selected': 'Seçilen olaylar',
  'integrations.detail.withdrawn': 'Etkisiz',
  'integrations.detail.withdrawnBody': '{events}: sözleşme artık izin vermiyor.',
  'integrations.scope.user': 'Kullanıcı ayarı',
  'integrations.scope.project': 'Proje ayarı',

  'capability.stop': 'İncelemeye hazır (Stop)',
  'capability.claudeWrite': 'Dosya düzenleme etkinliği (Write)',
  'capability.claudePermissionRequest': 'İzin istekleri',
  'capability.claudeAskUserQuestion': 'Sorular',
  'capability.codexRequestUserInput': 'Codex soruları',
  'capability.subagents': 'Alt ajanların başlaması ve bitmesi',
  'capability.interrupt': 'Durdurulan turlar (Interrupt)',

  'integrations.health.notChecked.label': 'Kontrol edilmedi.',
  'integrations.health.notChecked.hint': 'Onaydan önce bağlantıyı kontrol et.',
  'integrations.health.checking.label': 'Kontrol ediliyor…',
  'integrations.health.checking.hint': 'Hook ayarı ve son panel olayı okunuyor.',
  'integrations.health.configured.label': 'Hook kurulu, panel olayı henüz doğrulanmadı.',
  'integrations.health.configured.hint':
    'Bu yapılandırmadaki bir panel oturumu bir turu bitirsin, sonra yeniden kontrol et.',
  'integrations.health.verified.label': 'Doğrulandı.',
  'integrations.health.verified.hint':
    "Hook bu yapılandırmada Klauvie'ye ulaşıyor. Bu, güven vermez; onayı sen verirsin.",
  'integrations.health.needsRepair.label': 'Onarılmalı.',
  'integrations.health.needsRepair.hint':
    'Klauvie hook’u eksik ya da eski. Onar, dosyada nelerin değişeceğini önce sana gösterir.',
  'integrations.health.unknown.label': 'Kontrol tamamlanamadı.',
  'integrations.health.unknown.hint': 'Yeniden kontrol et.',
  'integrations.health.disconnected.label': 'Klauvie hook’u yok.',
  'integrations.health.disconnected.hint':
    'Bu yapılandırmada Klauvie’ye olay gönderen bir hook bulunmadı.',

  'integrations.form.label': 'Bağlantıyı onayla',
  'integrations.form.surfaceLegend': 'Bu yapılandırmayı nerede kullanıyorsun?',
  'integrations.form.eventsLegend': 'Klauvie hangi olaylardan durum ve bildirim üretsin?',
  'integrations.form.noneVerified': 'Bu yüzeyde henüz doğrulanmış bir olay yok; onay verilemez.',
  'integrations.form.pendingLabel': 'Henüz doğrulanmayanlar',
  'integrations.form.pendingItem': 'henüz doğrulanmadı',
  'integrations.form.note':
    'Onay bir olayı doğrulanmış yapmaz; yalnızca Klauvie’nin bu yapılandırmanın seçtiğin olaylarını kullanmasına izin verir. Hook dosyalarına dokunulmaz.',
  'integrations.form.approve': 'Onayla',
  'integrations.form.update': 'Onayı güncelle',

  'integrations.codex.step1Done':
    'Adım 1 tamam: Codex hook’u Klauvie’ye ulaşıyor. Adım 2: aşağıdan Klauvie onayını ver. Onay olmadan olaylar yalnız gözlemlenir, durum ve bildirim üretilmez.',
  'integrations.codex.twoApprovals':
    'Codex iki ayrı onay ister. 1) Codex Hooks ekranında yalnız Klauvie klasöründeki klauvie-hook.exe’yi çalıştıran hook’lara güven; hook komutu değişirse Codex yeniden güven ister. 2) Sonra Klauvie onayını ver. Klauvie Codex güvenini vermez ve değiştirmez.',

  // ---- notification centre (KL-011)
  'center.search.label': 'Bildirimlerde ara',
  'center.search.placeholder': 'Proje ve soru ara',
  'center.search.clear': 'Aramayı temizle',
  'center.tabs': 'Bildirimleri göster',
  'center.tab.new': 'Yeni',
  'center.tab.earlier': 'Geçmiş',
  'center.actions': 'Bildirim işlemleri',
  'center.resize': 'Bildirim panelini yeniden boyutlandır',
  'center.markAllRead': 'Tümünü okundu işaretle',
  'center.clearHistory': 'Geçmişi temizle',
  'center.today': 'Bugün',
  'center.yesterday': 'Dün',
  'center.list': 'Bildirimler',
  'center.loading': 'Bildirimler yükleniyor',
  'center.loadFailed': 'Bildirimler yüklenemedi. Ajanların etkilenmedi.',
  'center.summary': {
    one: '{count} bildirim',
    other: '{count} bildirim',
  },
  'center.shown': '{total} bildirimden {shown} tanesi gösteriliyor',
  'center.capped':
    'En yeni {max} bildirim gösteriliyor. Daha eskilere ulaşmak için filtreleri daralt.',
  'count.notifications': { one: '{count} bildirim', other: '{count} bildirim' },

  'center.select.row': 'Seç: {project}, {kind}, {when}',
  'center.select.all': 'Gösterilenlerin hepsini seç',
  'center.select.count': { one: '{count} seçili', other: '{count} seçili' },
  'center.select.clear': 'Seçimi temizle',
  'center.select.allShown': {
    one: 'Gösterilen bildirim seçili.',
    other: 'Gösterilen {count} bildirimin hepsi seçili.',
  },
  'center.select.pickMatching': 'Eşleşen {total} bildirimin hepsini seç',
  'center.select.matchingOn': {
    one: 'Bu filtrelerle eşleşen tek bildirim seçili.',
    other: 'Bu filtrelerle eşleşen {count} bildirimin hepsi seçili, gösterilmeyenler dahil.',
  },
  'center.select.onlyShown': 'Yalnızca gösterilenleri seç',
  'center.bulk': 'Seçime uygulanacak işlemler',
  'center.act.markRead': 'Okundu işaretle',
  'center.act.markUnread': 'Okunmadı işaretle',
  'center.act.delete': 'Sil',

  'center.row.markRead': 'Okundu işaretle: {project}',
  'center.row.markUnread': 'Okunmadı işaretle: {project}',
  'center.row.delete': 'Sil: {project}',
  'center.row.open': 'Ayrıntıyı aç: {project}',
  'center.row.go': 'Oturuma git: {project}',
  'center.row.show': 'İçeriği göster: {project}',
  'center.row.hide': 'İçeriği gizle: {project}',
  'center.row.show.short': 'İçerik',
  'center.row.hide.short': 'Gizle',
  'center.row.noContent': 'Bu not için kaydedilmiş soru ya da izin metni yok.',
  'center.state.unread': 'Okunmamış',
  'center.state.read': 'Okunmuş',
  'center.state.dismissed': 'Kapatılmış',

  'center.empty.filtered.title': 'Buna uyan bir şey yok.',
  'center.empty.filtered.body': 'Başka sözcüklerle ara.',
  'center.empty.unread.title': 'Hepsi tamam, {nickname}.',
  'center.empty.unread.body': 'Yeni not yok. Okuduklarını Geçmiş sekmesinde bulursun.',
  'center.empty.earlier.title': 'Geçmişte henüz bir şey yok.',
  'center.empty.earlier.body':
    'Okuduğun ya da kenara koyduğun notlar sen temizleyene kadar burada bekler.',

  'center.toast.markRead': {
    one: '{count} bildirim okundu işaretlendi',
    other: '{count} bildirim okundu işaretlendi',
  },
  'center.toast.markUnread': {
    one: '{count} bildirim okunmadı işaretlendi',
    other: '{count} bildirim okunmadı işaretlendi',
  },
  'center.toast.dismiss': {
    one: '{count} bildirim kapatıldı',
    other: '{count} bildirim kapatıldı',
  },
  'center.toast.delete': { one: '{count} bildirim silindi', other: '{count} bildirim silindi' },
  'center.toast.none': 'Değiştirilecek bir şey yoktu.',
  'center.toast.partial':
    'Şimdiye kadar {count} bildirim değişti. Bitirmek için işlemi yeniden çalıştır.',

  'center.confirm.markRead.title': {
    one: '{count} bildirim okundu işaretlensin mi?',
    other: '{count} bildirim okundu işaretlensin mi?',
  },
  'center.confirm.markRead.action': 'Okundu işaretle',
  'center.confirm.markUnread.title': {
    one: '{count} bildirim okunmadı işaretlensin mi?',
    other: '{count} bildirim okunmadı işaretlensin mi?',
  },
  'center.confirm.markUnread.action': 'Okunmadı işaretle',
  'center.confirm.dismiss.title': {
    one: '{count} bildirim kapatılsın mı?',
    other: '{count} bildirim kapatılsın mı?',
  },
  'center.confirm.dismiss.action': 'Kapat',
  'center.confirm.delete.title': {
    one: '{count} bildirim silinsin mi?',
    other: '{count} bildirim silinsin mi?',
  },
  'center.confirm.delete.action': 'Kalıcı olarak sil',
  'center.confirm.markAllRead.title': {
    one: '{count} okunmamış bildirim okundu işaretlensin mi?',
    other: '{count} okunmamış bildirimin hepsi okundu işaretlensin mi?',
  },
  'center.confirm.markAllRead.action': 'Tümünü okundu işaretle',
  'center.confirm.clearHistory.title': {
    one: '{count} geçmiş bildirim temizlensin mi?',
    other: '{count} geçmiş bildirimin hepsi temizlensin mi?',
  },
  'center.confirm.clearHistory.action': 'Geçmişi temizle',
  'center.confirm.scope.selection': 'Yalnızca seçtiğin bildirimlere uygulanır.',
  'center.confirm.scope.filtered':
    'Ekranda yüklü olanlara değil, geçerli sekme ve aramayla eşleşen her bildirime uygulanır.',
  'center.confirm.scope.history':
    'Yalnızca aramanla eşleşenlere değil, adı geçen her bildirime uygulanır.',
  'center.confirm.permanent':
    'Bu geri alınamaz. Bildirimler ve onlarla saklanan soru ve izin metni Klauvie’den kaldırılır. Oturumlar ve ajanlar etkilenmez.',
  'center.confirm.keeps': 'Oturumlar ve ajanlar etkilenmez.',
  'center.confirm.working': 'Çalışıyor…',

  // ---- errors
  'error.busy': 'Klauvie şu an meşgul. Biraz sonra yeniden dene.',
  'error.timeout': 'Yanıt zamanında gelmedi. Yeniden dene.',
  'error.shuttingDown': 'Klauvie kapanıyor.',
  'error.alreadyRunning': 'Klauvie başka bir pencerede zaten açık.',
  'error.runtimeUnavailable': 'İzleme şu an durdu. Yeniden denemeyi seç.',
  'error.invalidInput': 'Bu öğe artık geçerli değil. Liste yenilendi.',
  'error.invalidName':
    'En fazla 64 karakter kullan; satır sonu ya da gizli kontrol karakteri olmasın.',
  'error.notFound': 'Bu öğe artık listede değil. Liste yenilendi.',
  'error.rateLimited': 'Biraz bekleyip yeniden dene.',
  'error.pageNotOpened': 'Tarayıcı başlatılamadı. Yeniden dene.',
  'error.update.unreachable':
    'GitHub’a ulaşılamadı. İnternet bağlantını kontrol edip yeniden dene.',
  'error.update.tooManyRequests':
    'GitHub bu ağdan gelen çok sayıda soruyu yanıtladı. Bir saat sonra yeniden dene.',
  'error.update.unexpectedAnswer':
    'GitHub’ın yanıtı okunamadı; daha yeni bir sürüm olup olmadığı bilinmiyor. Sonra yeniden dene.',
  'error.update.unsupported':
    'Bu bilgisayarda güncelleme kontrolü yapılamıyor. Sürüm notları sayfasında bütün sürümler var.',
  'error.onboardingMoved': 'Kurulum bu arada ilerledi. Güncel adımı görmek için yeniden dene.',
  'error.storage': 'Yerel kayıt okunamadı ya da yazılamadı.',
  'error.internal': "Klauvie'de beklenmeyen bir hata oldu. Yeniden dene.",
  'error.folder.noWorkspace': 'Bu oturumun çalışma alanı bilinmiyor.',
  'error.folder.invalid': 'Çalışma alanı geçerli bir yerel klasör değil.',
  'error.folder.networkLocation': 'Ağ konumları güvenlik nedeniyle açılmıyor.',
  'error.folder.notFound': 'Klasör bulunamadı. Taşınmış ya da silinmiş olabilir.',
  'error.folder.openFailed': 'Dosya gezgini başlatılamadı. Yeniden dene.',
  'error.folder.unsupported': 'Bu sistemde klasör açma desteklenmiyor.',
  'error.session.noBridge':
    'Açık VS Code pencerelerinde Klauvie eklentisi yok. Eklentiyi kur ya da pencereyi yeniden yükle.',
  'error.session.noWindow': 'Bu proje VS Code’da açık değil. Orada açıp yeniden dene.',
  'error.session.elsewhere':
    'Bu oturum terminalde ya da Klauvie’nin ulaşamadığı bir pencerede çalışıyor. Oradan devam et.',
  'error.session.ambiguous':
    'Bu proje birden çok pencerede açık. Yanlış sohbet açılmasın diye hiçbir şey açılmadı. Birini kapatıp yeniden dene.',
  'error.session.noAnswer':
    'Bu sohbetin hangi pencerede olduğu anlaşılamadı, bu yüzden hiçbir şey açılmadı. Yeniden dene.',
  'error.session.notFound':
    'Bu sohbet sağlayıcının geçmişinde artık yok. Klauvie’deki kaydı duruyor.',
  'error.session.notRunning':
    'Bu sohbet şu anda açık değil. Claude Code’un sohbet geçmişinden açabilirsin.',
  'error.session.notFocused':
    'Doğru VS Code penceresi öne gelmedi. O pencereye geçip yeniden dene.',
  'error.session.notOpened':
    'VS Code sohbeti açmadı. Orada bir izin sorusu varsa yanıtla, sonra yeniden dene.',
  'error.session.unsupported': 'Bu tür bir oturum VS Code’da gösterilemiyor.',
  'error.trust.notApproved': 'Onaylamak için yetenekleri seçmen gerekiyor.',
  'error.trust.healthNotVerified':
    'Önce bağlantıyı kontrol et. Onay için doğrulanmış bir kontrol gerekiyor.',
  'error.trust.capabilityNotAllowed': 'Seçilen yetenek bu yüzeyde izinli değil.',
  'error.trust.unsupportedDirectory': 'Bu yapılandırma klasörü desteklenmiyor.',
  'error.trust.configurationNotFound': 'Bu yapılandırma artık bu bilgisayarda bulunmuyor.',
  'error.setup.expired': 'Bu onayın süresi doldu. Yeniden dene.',
  'error.setup.nothingToChange': 'Ayarlar zaten güncel. Bağlantıyı yeniden kontrol et.',
  'error.setup.changed': 'Dosya bu sırada değişti, bu yüzden üzerine yazılmadı. Yeniden dene.',
  'error.setup.conflict':
    'Dosyada elle değiştirilmiş ya da yinelenen bir Klauvie kaydı var. Onu kaldırıp yeniden dene.',
  'error.setup.invalidSettings':
    'Ayar dosyası okunamadı. Dosyayı sağlayıcının biçimine göre düzeltip yeniden dene.',
  'error.setup.forwarderMissing':
    'Klauvie’nin hook programı bulunamadı. Klauvie’yi yeniden kurup tekrar dene.',
  'error.setup.unsafeLocation':
    'Ayar dosyası bir bağlantı ya da desteklenmeyen bir konumda; değiştirilmedi.',
  'error.setup.fileAccess':
    'Ayar dosyasına yazılamadı. Dosyanın başka bir programda açık olmadığını kontrol et.',
  'error.bridge.packageMissing':
    'Eklentinin dosyası Klauvie’nin yanında yok, bu yüzden bir şey eklenmedi. Klauvie onsuz da izleyebilir.',
  'error.bridge.noEditor': 'VS Code az önceki yerinde değil, bir şey eklenmedi. Yeniden tara.',
  'error.bridge.refused':
    'VS Code eklentiyi ekleyemedi. Süren bir VS Code güncellemesi varsa bitmesini bekleyip yeniden dene.',
  'error.bridge.unfinished':
    'VS Code işini bitirdi ama eklenti yerinde yok. VS Code’u bir kez açıp yeniden dene.',
  // ---- masaüstü popup (KL-012). Yalnızca tür ve yer; soru ya da komut uygulamada kalır.
  'popup.region': 'Klauvie bildirimi',
  'popup.title.question': '{provider} bir soru soruyor',
  'popup.title.permission': '{provider} izin istiyor',
  'popup.title.attention': '{provider} dikkatini istiyor',
  'popup.title.review': '{provider} incelemeye hazır',
  'popup.project': 'Proje: {project}',
  'popup.hint': "Ayrıntılar Klauvie'de.",
  'popup.open': 'Bildirimi aç',
  'popup.openApp': "Klauvie'yi aç",
  'popup.goBusy': 'VS Code’da aranıyor…',
  'popup.close': "Popup'ı kapat",
  'popup.closeHint': "Popup'ı kapat. Bildirim okunmamış kalır.",
  'popup.more': {
    one: '+{count} bildirim daha bekliyor',
    other: '+{count} bildirim daha bekliyor',
  },
  'center.focus.gone': 'Bu bildirim artık listede değil.',
  // ---- Vie settings (KL-014G; design/VIE_SETTINGS.md)
  'settings.back': 'Geri',
  'settings.general': 'Genel',
  'settings.languageHint': "Klauvie'nin pencereleri ve tepsi menüsü bu dili kullanır.",
  'settings.sections': 'Ayar bölümleri',
  'settings.vie': 'Vie ve kişiselleştirme',
  'settings.notifications': 'Bildirimler',
  'settings.integrations': 'Entegrasyonlar',
  'settings.privacy': 'Gizlilik ve veri',
  'settings.about': 'Hakkında',
  'settings.limits': 'Plan limiti bildirimleri',
  'settings.limitsHint':
    '%75, %90 ve %100 kullanımda ve limit yenilenince haber verir. Her dönemde birer kez.',
  'settings.limitsFailed': 'Bu ayar okunamadı.',
  'settings.tryHint': 'Oturumlar ekranını açar; Vie her birini orada oynatır.',
  'settings.events.title': 'Hangi olaylar bildirilir?',
  'settings.events.hint':
    'Klauvie yalnızca her araç için onay verdiğin olayları haber verir. Onaylar Entegrasyonlar bölümünde.',
  'settings.events.action': 'Entegrasyonları aç',
  'settings.kept.title': 'Klauvie neleri saklar?',
  'settings.kept.yes':
    'Her oturum için adını, projesini, durumunu, saatlerini ve gelen bildirimleri. Bir bildirimde sana sorulan soru ile seçenekleri ya da izin bekleyen komutun kısa özeti bulunabilir.',
  'settings.kept.no':
    'Yazdığın mesajları, konuşmalarını, kaynak kodunu ve terminal çıktısını saklamaz.',
  'settings.kept.where': 'Hepsi bu bilgisayarda kalır. Klauvie kullanım istatistiği toplamaz.',
  'settings.clear.title': 'Oturum geçmişi',
  'settings.clear.hint':
    'Biten bütün oturumları ve bildirimlerini siler. Açık oturumlar, ayarların ve onayların kalır.',
  'settings.about.body':
    'Claude Code ve Codex oturumlarının ne yaptığını bu bilgisayarda gösterir.',
  'settings.about.failed': 'Bu bilgi okunamadı.',
  'settings.about.version': 'Sürüm',
  'settings.about.channel': 'Kanal',
  'settings.about.channel.stable': 'Kararlı',
  'settings.about.channel.prerelease': 'Deneme sürümü',
  'settings.about.channel.development': 'Geliştirme aşamasında, yayınlanmadı',
  'settings.about.links': 'GitHub’da',
  'settings.about.linksHint': 'Bunlar tarayıcında açılır.',
  'settings.about.repository': 'GitHub deposu',
  'settings.about.releaseNotes': 'Sürüm notları',
  'settings.about.newIssue': 'Sorun bildir',
  'settings.updates.title': 'Güncellemeler',
  'settings.updates.hint':
    'Klauvie yayınlanan sürümleri GitHub’a sorar. Sen istemeden bir şey indirmez ve kurmaz.',
  'settings.updates.automatic': 'Kendiliğinden kontrol et',
  'settings.updates.automaticHint': 'Klauvie açıkken, en fazla günde bir kez.',
  'settings.updates.check': 'Güncellemeleri kontrol et',
  'settings.updates.checking': 'Kontrol ediliyor…',
  'settings.updates.noReleases': 'Klauvie’nin henüz yayınlanmış bir sürümü yok.',
  'settings.updates.nothingNewer': 'Daha yeni bir sürüm yayınlanmamış.',
  'settings.updates.newer': 'Klauvie {version} yayınlandı.',
  'settings.updates.newerTrial': 'Klauvie {version} deneme sürümü olarak yayınlandı.',
  'settings.updates.offline':
    'Bu bilgisayar internete bağlı değil. Klauvie bağlantı olmadan da çalışır.',
  'settings.updates.offer': 'Klauvie {version} güncellemesi',
  'settings.updates.current': 'Bu sürüm',
  'settings.updates.new': 'Yeni sürüm',
  'settings.updates.download': 'Şimdi güncelle',
  'settings.updates.later': 'Daha sonra',
  'settings.updates.downloading': 'Güncelleme indiriliyor',
  'settings.updates.progress': '{received} / {total}',
  'settings.updates.ready':
    'Güncelleme indirildi ve imzası doğrulandı. Klauvie kapanır, güncellemeyi kurar ve yeniden açılır. Claude ve Codex oturumların çalışmaya devam eder, ama Klauvie kapalıyken bu oturumlarda olanlar kaydedilmez.',
  'settings.updates.install': 'Yeniden başlat ve kur',
  'settings.updates.installing': 'Klauvie güncellemeyi kurmak için kapanıyor…',
  'settings.updates.failed.unreachable':
    'Bağlantı koptuğu için indirme tamamlanmadı. Bu sürüm çalışmaya devam ediyor.',
  'settings.updates.failed.notAvailable':
    'Bu sürüm henüz buradan kurulamıyor. Daha sonra yeniden dene.',
  'settings.updates.failed.notVerified':
    'İndirilen dosyada Klauvie’nin imzası yok. Dosya silindi, hiçbir şey kurulmadı.',
  'settings.updates.failed.unexpectedSource':
    'İndirme Klauvie’ye ait olmayan bir adrese yönlendirildiği için durduruldu.',
  'settings.updates.failed.tooLarge':
    'Dosya bir güncellemeden çok daha büyük olduğu için indirme durduruldu.',
  'settings.updates.failed.notStarted':
    'Kurulum başlatılamadı. Diskte yer olduğundan emin olup yeniden dene.',
  'settings.updates.development': 'Bu kopya kaynak koddan derlendiği için kendini güncellemez.',
  'settings.updates.noKey':
    'Bu kopyada güncelleme kurulumu ayarlanmamış. Yeni sürümü GitHub’dan indirebilirsin.',
  'settings.updates.openReleases': 'Sürümler sayfasını aç',
  'settings.updates.last': 'Son kontrol: {when}',
  'settings.updates.never': 'Henüz kontrol edilmedi.',
  'settings.about.license': 'Kodun MIT lisansı',
  'settings.about.notices': 'Üçüncü taraf lisansları',
  'settings.about.noticesHint':
    'Klauvie’deki açık kaynak paketlerin lisansları. Metinler özgün dilinde.',
  'settings.about.showNotices': 'Metni göster',
  'settings.about.hideNotices': 'Metni gizle',
  'settings.retention.legend': 'Biten oturum geçmişini sakla',
  'settings.retention.seven': '7 gün',
  'settings.retention.sevenHint': 'Daha az kayıt, daha kısa liste.',
  'settings.retention.thirty': '30 gün',
  'settings.retention.thirtyHint': 'Bir ay geriye bakabilirsin.',
  'settings.retention.hint': 'Her şey bu bilgisayarda kalır. Eski geçmiş kendiliğinden silinir.',
  'settings.retention.failed': 'Geçmişin ne kadar saklandığı okunamadı.',
  'settings.retention.saved': {
    one: 'Geçmiş artık {count} gün saklanıyor.',
    other: 'Geçmiş artık {count} gün saklanıyor.',
  },
  'settings.retention.confirm.title': 'Yalnızca son 7 gün saklansın mı?',
  'settings.retention.confirm.body':
    '7 günden eski biten geçmiş bir sonraki temizlikte, eski yedekler hemen silinir. Bu geri alınamaz.',
  'settings.retention.confirm.action': '7 gün sakla',
  'vieSettings.nickname': 'Vie sana nasıl hitap etsin?',
  'vieSettings.nicknameHint': "Vie'nin konuşma balonunda görünür. Vie bunu sesli söylemez.",
  'vieSettings.preview': 'Önizleme',
  'vieSettings.activity': "Vie'nin hareketliliği",
  'vieSettings.activity.quiet': 'Sakin',
  'vieSettings.activity.quietHint':
    'Göz kırpar ve nefes alır, yalnızca önemli durumlarda hareket eder.',
  'vieSettings.activity.balanced': 'Dengeli',
  'vieSettings.activity.balancedHint': 'Arada küçük animasyonlar yapar.',
  'vieSettings.activity.playful': 'Oyuncu',
  'vieSettings.activity.playfulHint': 'Daha meraklıdır, daha çok sürpriz yapar.',
  'vieSettings.voice': "Vie'nin seslendirmeleri",
  'vieSettings.voiceHint': 'Vie her bildirimi bir kez sesli söyler.',
  'vieSettings.voiceTopics': 'Vie ne zaman konuşsun?',
  'vieSettings.voiceRequests': 'Sorular ve izinler',
  'vieSettings.voiceReviews': 'İncelemeye hazır işler',
  'vieSettings.voiceLimits': 'Plan limitleri',
  'vieSettings.voiceSetup': 'İlk kurulum',
  'vieSettings.easterEggs': 'Gizli animasyonlar ve sürprizler',
  'vieSettings.mouseTracking': 'Fare imlecini takip et',
  'vieSettings.mouseTrackingHint': 'Yalnızca bu pencerenin içinde.',
  'vieSettings.reducedMotion': 'Azaltılmış animasyon',
  'vieSettings.reducedMotionHint': 'Vie yerinde durur, bir pozla tepki verir.',
  'vieSettings.threeD': "Vie'yi 3D göster",
  'vieSettings.threeDHint': 'Kapalıyken sabit bir resim gösterilir, ekran kartı kullanılmaz.',
  'vieSettings.systemReduced': 'Sistemin azaltılmış hareket istiyor; Vie yerinde durur.',
  'vieSettings.slogan': 'Senin küçük kodlama arkadaşın',
  'vieSettings.volume': 'Ses düzeyi',
  'vieSettings.voicePreview': 'Örnek dinle',
  'vieSettings.voicePreviewOff': 'Örneği duymak için seslendirmeleri aç.',
  'vieSettings.voicePreviewMissing': 'Bu sürümde ses kaydı yok, Vie sessiz kalır.',
  'vieSettings.voicePreviewBusy': 'Başka bir seslendirme çalıyor. Bitince yeniden dene.',
  'vieSettings.demo.title': 'Animasyonları dene',
  'vieSettings.demo.hint':
    'Vie animasyonu panoda oynatır. Hiçbir şey gönderilmez ya da kaydedilmez; gerçek bir bildirim her zaman önce gelir.',
  'vieSettings.demo.reduced': 'Azaltılmış animasyon açık; Vie her birini sabit bir pozla gösterir.',
  'vieSettings.demo.main': 'Ana animasyonlar',
  'vieSettings.demo.eggs': 'Sürprizler',
  'vieSettings.demo.interactions': 'Etkileşimler',
  'vieSettings.demo.started': 'Oynatılıyor: {name}',
  'vieSettings.demo.busy': 'Vie şu an bir bildirimle ilgileniyor. Birazdan yeniden dene.',
  'vieSettings.demo.noRoom':
    'Bu pencere boyutunda {name} için yer yok. Pencereyi genişletmeyi dene.',
  'vieSettings.demo.unavailable': 'Önizlemeler, Vie 3D gösterilirken panoda oynar.',
  'vieSettings.demo.A01_WakeUp': 'Uyanma',
  'vieSettings.demo.A02_NotificationPull': 'Bildirim',
  'vieSettings.demo.A03_Celebration': 'Kutlama',
  'vieSettings.demo.A04_Thinking': 'Onay bekleme',
  'vieSettings.demo.A05_Depleted': 'Enerjisi bitti',
  'vieSettings.demo.A06_Sleep': 'Uyku',
  'vieSettings.demo.A07_Idle': 'Boşta hareket',
  'vieSettings.demo.R01_ReadyToReview': 'İncelemeye hazır',
  'vieSettings.demo.E01_Heart': 'Kalp',
  'vieSettings.demo.E02_SleepAccident': 'Uykulu kayma',
  'vieSettings.demo.E03_CuriousCursor': 'Meraklı imleç',
  'vieSettings.demo.E04_CatChase': 'Kedi kovalamaca',
  'vieSettings.demo.E05_DogChase': 'Köpek kovalamaca',
  'vieSettings.demo.E06_BirdChase': 'Kuş kovalamaca',
  'vieSettings.demo.E07_GhostTrick': 'Hayalet şakası',
  'vieSettings.demo.E08_StarPlay': 'Yıldız oyunu',
  'vieSettings.demo.E09_ClickWave': 'El sallama',
  'vieSettings.demo.E10_Tickle': 'Gıdıklanma',
  'vieSettings.demo.E11_ShortFlight': 'Kısa uçuş',
  'vieSettings.demo.I01_DragStretch': 'Sürükleme',
  'vieSettings.demo.I02_ReleaseRebound': 'Geri sekme',
  'vieSettings.demo.I03_HeadPat': 'Baş okşama',
};

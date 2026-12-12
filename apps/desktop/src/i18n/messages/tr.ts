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
  'common.closeMessage': 'Mesajı kapat',
  'common.closePanel': 'Paneli kapat',
  'common.selectEmpty': 'Seçilebilecek değer yok.',
  'common.selected': '{label} seçildi',
  'count.sessions': { one: '{count} oturum', other: '{count} oturum' },

  // ---- language selector (header)
  'language.label': 'Dil',
  'language.system': 'Sistem',

  // ---- shell
  'nav.main': 'Ana gezinme',
  'nav.sessions': 'Oturumlar',
  'nav.integrations': 'Entegrasyonlar',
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
  'strip.load.title': 'Panel verileri alınamadı.',
  'strip.load.body': 'Ajanların bundan etkilenmez. Yeniden deneyebilirsin.',
  'strip.stale.title': 'Panel güncellenemedi.',
  'strip.stale.body': 'Son alınan görünüm gösteriliyor.',

  // ---- session status
  'status.permission': 'İzin bekliyor',
  'status.question': 'Yanıtını bekliyor',
  'status.attention': 'İlgini bekliyor',
  'status.review': 'İncelemeye hazır',
  'status.activity': 'Son etkinlik',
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
  'sentence.attention': 'Ajan senin ilgini bekliyor.',
  'sentence.review':
    'Ajan durdu; sonucu gözden geçirebilirsin. Bu, görevin başarıyla bittiği anlamına gelmez.',
  'sentence.activity':
    'Bu oturumda en son bir etkinlik görüldü. Ajanın şu an çalıştığını göstermez.',
  'sentence.activityKnown':
    'Bu oturumda en son {activity} görüldü. Ajanın şu an çalıştığını göstermez.',
  'sentence.unknown':
    'Klauvie bu oturumun durumunu bilmiyor. Desteklenen bir olay geldiğinde güncellenir.',
  'sentence.ended': 'Bu oturum sona erdi. Yeni olay beklenmiyor.',

  'lastKnown.permission': 'Yeniden başlatmadan önce: izin bekliyordu',
  'lastKnown.question': 'Yeniden başlatmadan önce: yanıtını bekliyordu',
  'lastKnown.attention': 'Yeniden başlatmadan önce: ilgini bekliyordu',
  'lastKnown.review': 'Yeniden başlatmadan önce: incelemeye hazırdı',
  'lastKnown.activity': 'Yeniden başlatmadan önce: etkinlik görülmüştü',

  'kind.permission': 'İzin isteği',
  'kind.question': 'Soru',
  'kind.attention': 'İlgi isteği',
  'kind.review': 'İncelemeye hazır',
  'kind.activity': 'Etkinlik',
  'kind.unknown': 'Bildirim',
  'kind.ended': 'Bildirim',

  // ---- sections
  'section.all.label': 'Tümü',
  'section.waiting.heading': 'Seni bekleyenler',
  'section.waiting.label': 'Seni bekleyenler',
  'section.waiting.short': 'Bekleyen',
  'section.review.heading': 'İncelemeye hazır',
  'section.review.label': 'İncelemeye hazır',
  'section.review.short': 'İnceleme',
  'section.activity.heading': 'Etkinlik görülen',
  'section.activity.label': 'Etkinlik',
  'section.activity.short': 'Etkinlik',
  'section.lastKnown.heading': 'Önceki çalıştırmadan · son bilinen',
  'section.lastKnown.label': 'Son bilinen',
  'section.lastKnown.short': 'Son bilinen',
  'section.lastKnown.description':
    'Klauvie yeniden başlatıldı. Bu oturumlardan henüz yeni olay gelmedi; durumları değişmiş olabilir.',
  'section.other.heading': 'Diğer',
  'section.other.label': 'Diğer',
  'section.other.short': 'Diğer',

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
  'time.inState': 'Bu durumda geçen süre · başlangıç {start}',
  'time.lastEventAgo': 'son olay {when}',

  // ---- dashboard
  'dash.empty.title': 'Henüz oturum yok.',
  'dash.empty.body': "Claude Code veya Codex'te ilk olay geldiğinde oturum burada görünecek.",
  'dash.empty.action': 'Entegrasyonları kontrol et',
  'dash.filtered.title': 'Bu filtreyle eşleşen oturum yok.',
  'dash.waitingEmpty': 'Seni bekleyen bir şey yok.',
  'dash.waitingEmptyStale':
    'Bu çalıştırmada henüz yeni olay gelmedi. Aşağıda yeniden başlatmadan önceki durumlar var.',
  'project.unknown': 'Bilinmeyen çalışma alanı',

  // ---- Vie's desk
  'desk.empty': 'Masa boş, okunmamış not yok.',
  'desk.greeting': 'Hey Boss! Bunlara bir bakalım mı?',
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

  // ---- session card
  'card.session': ' · oturum ',
  'card.unread': { one: 'okunmamış not', other: '{count} okunmamış not' },
  'card.openFolder': 'Klasörü aç: {title}',
  'card.options': '{title} için seçenekler',
  'menu.details': 'Ayrıntılar',
  'menu.notifications': 'Bu oturumun bildirimleri',
  'menu.technical': 'Teknik ayrıntılar',
  'menu.copyId': 'Oturum kimliğini kopyala',
  'toast.idCopied': 'Oturum kimliği kopyalandı',
  'toast.copyFailed': 'Kopyalanamadı. Yeniden dene.',
  'toast.approved': 'Bağlantı onaylandı.',
  'toast.revoked': 'Güven geri alındı.',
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
  'drawer.explainQuestion': 'Okundu ve Kapat ne yapar?',
  'drawer.explainRead': 'Okundu',
  'drawer.explainDismiss': 'Kapat',
  'drawer.explainAnd': 've',
  'drawer.explainRest':
    'yalnızca bildirimi etkiler; ajanın durumunu değiştirmez. İkisi birbirinden bağımsızdır: okundu işaretlemek kapatmaz, kapatmak okundu işaretlemez. Klasörü açmak veya bu paneli açmak hiçbirini yapmaz.',
  'drawer.noOpen': 'Bu oturum için açık bildirim yok.',
  'drawer.hint':
    "Okundu: not masadan kalkar, Bildirimler'de durur. Kapat: bildirimi kapatır. İkisi de ajanın durumuna dokunmaz.",
  'drawer.dismissed': 'Kapatılanlar',
  'drawer.markRead': 'Okundu olarak işaretle',
  'drawer.read': 'Okundu',
  'drawer.dismiss': 'Kapat',
  'drawer.noteUnread': 'okunmadı',
  'drawer.noteRead': 'okundu {when}',
  'drawer.noteDismissed': 'kapatıldı {when}',
  'drawer.goToSession': 'Oturuma git',
  'drawer.goDisabled': 'Oturuma git, doğrulanana kadar kapalı.',
  'drawer.openFolder': 'Klasörü aç',

  'tech.title': 'Teknik ayrıntılar',
  'tech.hint': 'kimlik, yol, kanıt',
  'tech.sessionId': 'Oturum kimliği',
  'tech.workspace': 'Çalışma alanı',
  'tech.configurationId': 'Yapılandırma kimliği',
  'tech.providerSource': 'Sağlayıcı · kaynak',
  'tech.surfaceDeclared': '{surface} (beyan) · yapılandırmadan türetildi; domain alanı değil',
  'tech.domainState': 'Domain durumu',
  'tech.times': 'Zamanlar',
  'tech.lastEvent': 'Son olay {when}',
  'tech.stateChanged': 'durum değişimi {when}',
  'tech.lastActivity': 'son etkinlik {when}',
  'tech.reliability': 'Veri güvenilirliği',

  // ---- integrations
  'integrations.loadFailed': 'Entegrasyonlar okunamadı.',
  'integrations.trustLoadFailed.title': 'Bağlantı onayları okunamadı.',
  'integrations.trustLoadFailed.body': 'Bu çalıştırmada onaylı bağlantı yokmuş gibi davranılıyor.',
  'integrations.lead':
    'Klauvie bir yapılandırmanın olaylarından ancak sen onaylarsan durum ve bildirim üretir. Bu ekran hook kurmaz, onarmaz ve hook dosyalarını değiştirmez.',
  'integrations.found': 'Bulunan yapılandırmalar',
  'integrations.foundNone': 'Bu bilgisayarda Claude Code veya Codex yapılandırması bulunamadı.',
  'integrations.approvedHeading': 'Onaylı bağlantılar',
  'integrations.approvedNone': 'Henüz onaylı bağlantı yok.',
  'integrations.approved': 'Onaylı',
  'integrations.check': 'Bağlantıyı kontrol et',
  'integrations.recheck': 'Yeniden kontrol et',
  'integrations.scope.user': 'Kullanıcı ayarı',
  'integrations.scope.project': 'Proje ayarı',

  'capability.stop': 'İncelemeye hazır (Stop)',
  'capability.claudeWrite': 'Dosya düzenleme etkinliği (Write)',
  'capability.claudePermissionRequest': 'İzin istekleri',
  'capability.claudeAskUserQuestion': 'Sorular',
  'capability.codexRequestUserInput': 'Codex soruları',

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
    'Hook ayarı beklenen biçimde değil. Bu ekran hook dosyalarını değiştirmez.',
  'integrations.health.unknown.label': 'Kontrol tamamlanamadı.',
  'integrations.health.unknown.hint': 'Yeniden kontrol et.',
  'integrations.health.disconnected.label': 'Klauvie hook’u yok.',
  'integrations.health.disconnected.hint':
    'Bu yapılandırmada Klauvie’ye olay gönderen bir hook bulunmadı.',

  'integrations.validity.needsReapproval':
    'Geçersiz: klasör taşınmış ya da silinmiş olabilir. Yeniden onay gerekir.',
  'integrations.validity.unreadable': 'Kayıt okunamadı. Güveni geri alıp yeniden onayla.',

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
  'integrations.codex.bothDone':
    'Hook ulaşıyor ve Klauvie onayı verilmiş. Hook komutu değişirse Codex yeniden güven ister; bu onay Klauvie onayını etkilemez.',
  'integrations.codex.twoApprovals':
    'Codex iki ayrı onay ister. 1) Codex Hooks ekranında yalnız “Klauvie managed local hook” kayıtlarını güven; hook komutu değişirse Codex yeniden güven ister. 2) Sonra Klauvie onayını ver. Klauvie Codex güvenini vermez ve değiştirmez.',

  'integrations.record.surface': 'Yüzey',
  'integrations.record.declared': '{surface} (beyan)',
  'integrations.record.selected': 'Seçilen olaylar',
  'integrations.record.withdrawn': 'Etkisiz',
  'integrations.record.withdrawnBody': '{events}: sözleşme artık izin vermiyor.',
  'integrations.record.approval': 'Onay',
  'integrations.record.approvedAt': '{when} · sözleşme sürümü {version}',
  'integrations.record.revokeGroup': 'Güveni geri al',
  'integrations.record.revokeBody':
    'Yeni olaylar durum ve bildirim üretmez. Bu yapılandırmanın oturumları son bilinen durumda kalır; açık bildirimler silinmez. Hook dosyalarına dokunulmaz.',
  'integrations.record.revoke': 'Güveni geri al',
  'integrations.record.revokeAsk': 'Güveni geri al…',
  'integrations.record.cancel': 'Vazgeç',

  // ---- errors
  'error.busy': 'Klauvie şu an meşgul. Biraz sonra yeniden dene.',
  'error.timeout': 'Yanıt zamanında gelmedi. Yeniden dene.',
  'error.shuttingDown': 'Klauvie kapanıyor.',
  'error.alreadyRunning': 'Klauvie başka bir pencerede zaten açık.',
  'error.runtimeUnavailable': 'İzleme şu an durdu. Yeniden denemeyi seç.',
  'error.invalidInput': 'Bu öğe artık geçerli değil. Liste yenilendi.',
  'error.notFound': 'Bu öğe artık listede değil. Liste yenilendi.',
  'error.rateLimited': 'Biraz bekleyip yeniden dene.',
  'error.storage': 'Yerel kayıt okunamadı ya da yazılamadı.',
  'error.internal': "Klauvie'de beklenmeyen bir hata oldu. Yeniden dene.",
  'error.folder.noWorkspace': 'Bu oturumun çalışma alanı bilinmiyor.',
  'error.folder.invalid': 'Çalışma alanı geçerli bir yerel klasör değil.',
  'error.folder.networkLocation': 'Ağ konumları güvenlik nedeniyle açılmıyor.',
  'error.folder.notFound': 'Klasör bulunamadı. Taşınmış ya da silinmiş olabilir.',
  'error.folder.openFailed': 'Dosya gezgini başlatılamadı. Yeniden dene.',
  'error.folder.unsupported': 'Bu sistemde klasör açma desteklenmiyor.',
  'error.trust.notApproved': 'Onaylamak için yetenekleri seçmen gerekiyor.',
  'error.trust.healthNotVerified':
    'Önce bağlantıyı kontrol et. Onay için doğrulanmış bir kontrol gerekiyor.',
  'error.trust.capabilityNotAllowed': 'Seçilen yetenek bu yüzeyde izinli değil.',
  'error.trust.unsupportedDirectory': 'Bu yapılandırma klasörü desteklenmiyor.',
  'error.trust.configurationNotFound': 'Bu yapılandırma artık bu bilgisayarda bulunmuyor.',
};

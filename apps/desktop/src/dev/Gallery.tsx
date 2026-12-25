// Development-only component gallery (PR-B). Loaded by main.tsx only when import.meta.env.DEV.
import { useState, type ReactNode } from 'react';
import { BellOff, Check, Copy, FileText, FolderOpen, Info, List, LogIn, X } from 'lucide-react';

import vieStillSrc from '../assets/vie/vie-still-880.webp';
import {
  BrandMark,
  Button,
  DemoTag,
  Disclosure,
  Drawer,
  DrawerLayout,
  EmptyState,
  IconButton,
  InfoButton,
  InfoText,
  Menu,
  PaperActions,
  PaperButton,
  PaperFoot,
  PaperNote,
  PaperSays,
  PaperSlip,
  ProviderMark,
  SegmentedNav,
  Select,
  SkeletonList,
  StatusTag,
  ToastProvider,
  Tooltip,
  useDisclosure,
  useToast,
} from '../components/ui';
import { paperToneFor } from '../lib/paper';
import {
  CATEGORY_ITEMS,
  NOTES,
  PROVIDER_COUNTS,
  STATUS_KINDS,
  type Category,
  type ProviderFilter,
  type ProviderOption,
} from './fixtures';

const PROVIDER_OPTIONS: ProviderOption[] = [
  {
    value: 'all',
    label: 'Tüm sağlayıcılar',
    count: PROVIDER_COUNTS.all,
    separatorAfter: true,
    leading: (
      <span className="inline-flex gap-[3px]">
        <ProviderMark provider="claude" size={20} />
        <ProviderMark provider="codex" size={20} />
      </span>
    ),
  },
  {
    value: 'claude',
    label: 'Claude Code',
    count: PROVIDER_COUNTS.claude,
    leading: <ProviderMark provider="claude" size={20} />,
  },
  {
    value: 'codex',
    label: 'Codex',
    count: PROVIDER_COUNTS.codex,
    leading: <ProviderMark provider="codex" size={20} />,
  },
];

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mt-6">
      <h3 className="mb-2.5 text-[16px] font-semibold">{title}</h3>
      {children}
    </section>
  );
}

function ToastDemo() {
  const toast = useToast();
  return (
    <Button size="sm" icon={Copy} onClick={() => toast.show('Oturum kimliği kopyalandı')}>
      Kimliği kopyala
    </Button>
  );
}

function StatusInfo() {
  const { triggerProps, panelProps } = useDisclosure();
  return (
    <div className="grid max-w-[360px] gap-1.5 rounded-card bg-surface px-4 py-3.5">
      <div className="flex items-center gap-2">
        <StatusTag kind="permission" />
        <InfoButton question="Bu durum ne kadar güncel?" className="ml-auto" {...triggerProps} />
      </div>
      <InfoText {...panelProps}>
        Durum son alınan olaya dayanır. Ajan bu sırada başka bir şey yapıyor olabilir.
      </InfoText>
    </div>
  );
}

function DrawerContent() {
  const tone = paperToneFor(0);
  return (
    <>
      <div className="mt-1 grid gap-1.5 rounded-card bg-surface px-4 py-3.5">
        <StatusTag kind="permission" />
        <p className="text-[13px] text-ink-muted">Örnek veri. Gerçek oturum değil.</p>
      </div>
      <h3 className="mt-5 mb-2.5 text-[13px] font-semibold text-ink-muted">Vie&apos;nin notu</h3>
      <PaperSlip tone={tone}>
        <PaperSays>İznini bekliyor. Karar senin.</PaperSays>
        <PaperFoot status="permission" />
        <PaperActions>
          <PaperButton icon={Check}>Okundu</PaperButton>
          <PaperButton icon={BellOff}>Kapat</PaperButton>
        </PaperActions>
      </PaperSlip>
      <p className="mx-0.5 mt-2.5 text-[13px] text-ink-muted">
        Okundu: not masadan kalkar, Bildirimler&apos;de durur. Kapat: bildirimi kapatır. İkisi de
        ajanın durumuna dokunmaz.
      </p>
    </>
  );
}

export default function Gallery() {
  const [provider, setProvider] = useState<ProviderFilter>('all');
  const [category, setCategory] = useState<Category>('all');
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [disabledProvider, setDisabledProvider] = useState<ProviderFilter>('all');

  const drawer = (
    <Drawer
      open={drawerOpen}
      onClose={() => setDrawerOpen(false)}
      sessionKey="demo-klauvie"
      leading={<ProviderMark provider="claude" size={40} />}
      title={
        <>
          klauvie
          <span className="block text-[13px] font-normal text-ink-muted">Claude Code · Demo</span>
        </>
      }
      footer={
        <div className="grid gap-2">
          <div className="flex gap-2">
            <Button
              variant="primary"
              icon={LogIn}
              disabled
              className="flex-1"
              aria-describedby="go-note"
            >
              Oturuma git
            </Button>
            <IconButton icon={FolderOpen} label="Klasörü aç" variant="base" disabled />
          </div>
          <p id="go-note" className="flex items-center gap-2 text-[12px] text-ink-muted">
            <DemoTag /> Doğrulanana kadar production&apos;da kapalı.
          </p>
        </div>
      }
    >
      <DrawerContent />
    </Drawer>
  );

  return (
    <ToastProvider>
      <div className="grid h-full grid-cols-[224px_minmax(0,1fr)]">
        <nav aria-label="Galeri" className="flex flex-col border-r border-divider px-3 pt-3.5 pb-4">
          <BrandMark className="mb-3.5 px-1.5" />
          <p className="mt-auto px-2 text-[12px] leading-snug text-ink-muted">
            Geliştirme galerisi. Production derlemesinde yer almaz.
          </p>
        </nav>
        <DrawerLayout drawer={drawer}>
          <div className="grid h-full min-h-0 grid-rows-[64px_minmax(0,1fr)]">
            <header className="flex items-center gap-3 px-6">
              <h1 className="mr-auto text-[24px] font-bold tracking-[-0.015em]">Bileşenler</h1>
              <DemoTag />
              <Select
                label="Sağlayıcı"
                options={PROVIDER_OPTIONS}
                value={provider}
                onChange={setProvider}
                formatCount={(n) => `${n} oturum`}
              />
            </header>
            <div className="min-h-0 overflow-y-auto px-6 pb-8">
              <div className="sticky top-0 z-[2] bg-background pt-1 pb-1.5">
                <SegmentedNav items={CATEGORY_ITEMS} value={category} onChange={setCategory} />
              </div>

              <Section title="Vie'nin masası">
                <div className="grid grid-cols-[124px_minmax(0,1fr)] items-end gap-x-4">
                  <img src={vieStillSrc} alt="" width={124} height={109} className="select-none" />
                  <div className="flex gap-3.5 pt-4">
                    {NOTES.map((note, index) => (
                      <PaperNote
                        key={note.sequence}
                        tone={paperToneFor(note.sequence)}
                        index={index}
                        provider={note.provider}
                        title={note.project}
                        says={note.says}
                        status={note.status}
                        time={note.time}
                        onOpen={() => setDrawerOpen(true)}
                        className="max-w-[184px] flex-1"
                      />
                    ))}
                  </div>
                </div>
              </Section>

              <Section title="Düğmeler">
                <div className="flex flex-wrap items-center gap-2">
                  <Button variant="primary" onClick={() => setDrawerOpen(true)}>
                    Paneli aç
                  </Button>
                  <Button icon={FileText}>Teknik ayrıntılar</Button>
                  <Button variant="ghost">Filtreyi temizle</Button>
                  <Button disabled>Devre dışı</Button>
                  <Button size="sm" icon={List}>
                    Bildirimler
                  </Button>
                  <Tooltip content="Örnek ipucu: kısa ek bilgi">
                    <IconButton icon={Info} label="İpucunu göster" />
                  </Tooltip>
                  <Menu
                    label="klauvie oturum eylemleri"
                    items={[
                      { id: 'details', label: 'Ayrıntılar', onSelect: () => setDrawerOpen(true) },
                      {
                        id: 'notifications',
                        label: 'Bu oturumun bildirimleri',
                        onSelect: () => {},
                      },
                      { id: 'technical', label: 'Teknik ayrıntılar', onSelect: () => {} },
                      { id: 'copy', label: 'Oturum kimliğini kopyala', onSelect: () => {} },
                    ]}
                  />
                  <ToastDemo />
                  <IconButton icon={X} label="Kapat" size="sm" />
                </div>
              </Section>

              <Section title="Sağlayıcı ve durum">
                <div className="flex flex-wrap items-center gap-3">
                  {([20, 24, 36, 40] as const).map((size) => (
                    <ProviderMark key={`cc-${size}`} provider="claude" size={size} />
                  ))}
                  {([20, 24, 36, 40] as const).map((size) => (
                    <ProviderMark key={`cx-${size}`} provider="codex" size={size} />
                  ))}
                </div>
                <div className="mt-3 grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-x-4 gap-y-2.5">
                  {STATUS_KINDS.map((kind) => (
                    <StatusTag key={kind} kind={kind} activityCategory="Dosya düzenleme" />
                  ))}
                  <StatusTag kind="review" lastKnown />
                  <StatusTag kind="permission" unread />
                </div>
              </Section>

              <Section title="Bilgi ve açılır bölüm">
                <StatusInfo />
                <Disclosure summary="Kapatılanlar · 1" className="mt-2 max-w-[360px]">
                  <p className="px-1 text-[13px] text-ink-muted">Örnek içerik.</p>
                </Disclosure>
                <div className="mt-2 flex items-center gap-3">
                  <Select
                    label="Bildirim türü"
                    options={[]}
                    value={disabledProvider}
                    onChange={setDisabledProvider}
                  />
                  <Select
                    label="Sağlayıcı (devre dışı)"
                    options={PROVIDER_OPTIONS}
                    value="all"
                    onChange={() => {}}
                    disabled
                  />
                </div>
              </Section>

              <Section title="Boş ve yükleniyor">
                <EmptyState
                  title="Bu filtreyle eşleşen oturum yok."
                  action={
                    <Button size="sm" onClick={() => setCategory('all')}>
                      Filtreyi temizle
                    </Button>
                  }
                />
                <SkeletonList count={2} label="Oturumlar yükleniyor" />
              </Section>
            </div>
          </div>
        </DrawerLayout>
      </div>
    </ToastProvider>
  );
}

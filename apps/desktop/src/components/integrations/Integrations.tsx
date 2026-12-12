import { useId, useState, type FormEvent } from 'react';
import {
  CircleAlert,
  CircleCheck,
  CircleDashed,
  CircleHelp,
  LoaderCircle,
  ShieldCheck,
  Unplug,
  Wrench,
  type LucideIcon,
} from 'lucide-react';

import { api } from '../../api/client';
import type {
  Capability,
  ConnectionHealth,
  Scope,
  Surface,
  TrustCandidateView,
  TrustRecordView,
  TrustValidity,
  TrustView,
} from '../../api/types';
import { cn } from '../../lib/cn';
import { absolute } from '../../lib/time';
import { Button, EmptyState, Icon, PROVIDER_NAME, ProviderMark, useToast } from '../ui';
import { SURFACE_LABEL } from '../dashboard/actions';
import type { TrustState } from './useTrust';

export const CAPABILITY_LABEL: Record<Capability, string> = {
  stop: 'İncelemeye hazır (Stop)',
  claudeWrite: 'Dosya düzenleme etkinliği (Write)',
  claudePermissionRequest: 'İzin istekleri',
  claudeAskUserQuestion: 'Sorular',
  codexRequestUserInput: 'Codex soruları',
};

const SCOPE_LABEL: Record<Scope, string> = {
  user: 'Kullanıcı ayarı',
  project: 'Proje ayarı',
};

interface HealthSpec {
  label: string;
  hint: string;
  icon: LucideIcon;
  tone: string;
}

/** Connection check results (DESKTOP.md "PanelTrust"). A check never grants trust. */
export const HEALTH: Record<ConnectionHealth, HealthSpec> = {
  notChecked: {
    label: 'Kontrol edilmedi.',
    hint: 'Onaydan önce bağlantıyı kontrol et.',
    icon: CircleDashed,
    tone: 'text-ink-muted',
  },
  checking: {
    label: 'Kontrol ediliyor…',
    hint: 'Hook ayarı ve son panel olayı okunuyor.',
    icon: LoaderCircle,
    tone: 'text-active',
  },
  configured: {
    label: 'Hook kurulu, panel olayı henüz doğrulanmadı.',
    hint: 'Bu yapılandırmadaki bir panel oturumu bir turu bitirsin, sonra yeniden kontrol et.',
    icon: CircleHelp,
    tone: 'text-warning',
  },
  verified: {
    label: 'Doğrulandı.',
    hint: "Hook bu yapılandırmada Klauvie'ye ulaşıyor. Bu, güven vermez; onayı sen verirsin.",
    icon: CircleCheck,
    tone: 'text-active',
  },
  needsRepair: {
    label: 'Onarılmalı.',
    hint: 'Hook ayarı beklenen biçimde değil. Bu ekran hook dosyalarını değiştirmez.',
    icon: Wrench,
    tone: 'text-error',
  },
  unknown: {
    label: 'Kontrol tamamlanamadı.',
    hint: 'Yeniden kontrol et.',
    icon: CircleAlert,
    tone: 'text-warning',
  },
  disconnected: {
    label: 'Klauvie hook’u yok.',
    hint: 'Bu yapılandırmada Klauvie’ye olay gönderen bir hook bulunmadı.',
    icon: Unplug,
    tone: 'text-ink-muted',
  },
};

const VALIDITY_LABEL: Record<TrustValidity, string | null> = {
  valid: null,
  needsReapproval: 'Geçersiz: klasör taşınmış ya da silinmiş olabilir. Yeniden onay gerekir.',
  unreadable: 'Kayıt okunamadı. Güveni geri alıp yeniden onayla.',
};

function ApprovalForm({
  candidate,
  busy,
  onApprove,
}: {
  candidate: TrustCandidateView;
  busy: boolean;
  onApprove: (surface: Surface, capabilities: Capability[]) => void;
}) {
  const id = useId();
  const [surface, setSurface] = useState<Surface | null>(null);
  const [chosen, setChosen] = useState<ReadonlySet<Capability>>(new Set());
  const allowed = surface
    ? candidate.capabilities.filter((option) => option[surface]).map((o) => o.capability)
    : [];
  const pending = surface
    ? candidate.capabilities.filter((option) => !option[surface]).map((o) => o.capability)
    : [];
  const selected = allowed.filter((capability) => chosen.has(capability));
  const ready = surface !== null && selected.length > 0 && !busy;

  const choose = (next: Surface) => {
    setSurface(next);
    setChosen(new Set()); // Nothing is preselected, also after a surface change.
  };
  const toggle = (capability: Capability) =>
    setChosen((current) => {
      const next = new Set(current);
      if (next.has(capability)) next.delete(capability);
      else next.add(capability);
      return next;
    });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (ready) onApprove(surface, selected);
  };

  return (
    <form className="intg-form" onSubmit={submit} aria-label="Bağlantıyı onayla">
      <fieldset>
        <legend>Bu yapılandırmayı nerede kullanıyorsun?</legend>
        {(['vsCodePanel', 'cli'] as const).map((value) => (
          <label key={value} className="intg-choice">
            <input
              type="radio"
              name={`${id}-surface`}
              value={value}
              checked={surface === value}
              onChange={() => choose(value)}
            />
            {SURFACE_LABEL[value]}
          </label>
        ))}
      </fieldset>
      {surface && (
        <fieldset>
          <legend>Klauvie hangi olaylardan durum ve bildirim üretsin?</legend>
          {allowed.length === 0 && (
            <p className="intg-note">Bu yüzeyde henüz doğrulanmış bir olay yok; onay verilemez.</p>
          )}
          {allowed.map((capability) => (
            <label key={capability} className="intg-choice">
              <input
                type="checkbox"
                checked={chosen.has(capability)}
                onChange={() => toggle(capability)}
              />
              {CAPABILITY_LABEL[capability]}
            </label>
          ))}
          {pending.length > 0 && (
            <ul className="intg-pending" aria-label="Henüz doğrulanmayanlar">
              {pending.map((capability) => (
                <li key={capability}>
                  {CAPABILITY_LABEL[capability]} · <span>henüz doğrulanmadı</span>
                </li>
              ))}
            </ul>
          )}
        </fieldset>
      )}
      <p className="intg-note">
        Onay bir olayı doğrulanmış yapmaz; yalnızca Klauvie’nin bu yapılandırmanın seçtiğin
        olaylarını kullanmasına izin verir. Hook dosyalarına dokunulmaz.
      </p>
      <Button type="submit" size="sm" variant="primary" disabled={!ready}>
        {candidate.trusted ? 'Onayı güncelle' : 'Onayla'}
      </Button>
    </form>
  );
}

function CandidateCard({
  candidate,
  busy,
  onCheck,
  onApprove,
}: {
  candidate: TrustCandidateView;
  busy: boolean;
  onCheck: () => void;
  onApprove: (surface: Surface, capabilities: Capability[]) => void;
}) {
  const titleId = useId();
  const health = HEALTH[candidate.health];
  const checking = candidate.health === 'checking';
  return (
    <article className="intg-card" aria-labelledby={titleId} aria-busy={checking || undefined}>
      <div className="intg-head">
        <ProviderMark provider={candidate.provider} size={24} />
        <div className="intg-who">
          <h3 id={titleId} className="intg-title">
            {PROVIDER_NAME[candidate.provider]} · {SCOPE_LABEL[candidate.scope]}
          </h3>
          <p className="intg-dir mono-text">{candidate.directory}</p>
        </div>
        {candidate.trusted && (
          <span className="intg-badge">
            <Icon icon={ShieldCheck} size={15} />
            Onaylı
          </span>
        )}
      </div>
      <p className="intg-health">
        <Icon icon={health.icon} size={16} className={cn('intg-health-icon', health.tone)} />
        <span>
          <b>{health.label}</b> {health.hint}
        </span>
      </p>
      <div className="intg-acts">
        <Button size="sm" disabled={checking || busy} onClick={onCheck}>
          {candidate.health === 'notChecked' ? 'Bağlantıyı kontrol et' : 'Yeniden kontrol et'}
        </Button>
      </div>
      {candidate.provider === 'codex' && <p className="intg-note">{codexStepNote(candidate)}</p>}
      {candidate.health === 'verified' && (
        <ApprovalForm candidate={candidate} busy={busy} onApprove={onApprove} />
      )}
    </article>
  );
}

/**
 * Codex asks for two separate approvals. Codex's own hook trust (its Hooks screen) decides
 * whether the hook runs at all; Klauvie's approval decides whether its events change state.
 * Neither grants the other, and Klauvie never edits Codex's trust.
 */
function codexStepNote(candidate: TrustCandidateView): string {
  if (candidate.health === 'verified' && !candidate.trusted) {
    return 'Adım 1 tamam: Codex hook’u Klauvie’ye ulaşıyor. Adım 2: aşağıdan Klauvie onayını ver. Onay olmadan olaylar yalnız gözlemlenir, durum ve bildirim üretilmez.';
  }
  if (candidate.health === 'verified') {
    return 'Hook ulaşıyor ve Klauvie onayı verilmiş. Hook komutu değişirse Codex yeniden güven ister; bu onay Klauvie onayını etkilemez.';
  }
  return 'Codex iki ayrı onay ister. 1) Codex Hooks ekranında yalnız “Klauvie managed local hook” kayıtlarını güven; hook komutu değişirse Codex yeniden güven ister. 2) Sonra Klauvie onayını ver. Klauvie Codex güvenini vermez ve değiştirmez.';
}

function RecordCard({
  record,
  busy,
  onRevoke,
}: {
  record: TrustRecordView;
  busy: boolean;
  onRevoke: () => void;
}) {
  const titleId = useId();
  const [confirming, setConfirming] = useState(false);
  const problem = VALIDITY_LABEL[record.validity];
  return (
    <article className="intg-card" aria-labelledby={titleId}>
      <div className="intg-head">
        <ProviderMark provider={record.provider} size={24} />
        <div className="intg-who">
          <h3 id={titleId} className="intg-title">
            {PROVIDER_NAME[record.provider]}
            {record.scope && ` · ${SCOPE_LABEL[record.scope]}`}
          </h3>
          <p className="intg-dir mono-text">{record.directory}</p>
        </div>
      </div>
      {problem && (
        <p className="intg-health">
          <Icon icon={CircleAlert} size={16} className="intg-health-icon text-warning" />
          <span>{problem}</span>
        </p>
      )}
      <dl className="tech-list intg-facts">
        <div>
          <dt>Yüzey</dt>
          <dd>{record.surface ? `${SURFACE_LABEL[record.surface]} (beyan)` : 'Bilinmiyor'}</dd>
        </div>
        <div>
          <dt>Seçilen olaylar</dt>
          <dd>{record.selected.map((c) => CAPABILITY_LABEL[c]).join(', ') || 'Yok'}</dd>
        </div>
        {record.withdrawn.length > 0 && (
          <div>
            <dt>Etkisiz</dt>
            <dd>
              {record.withdrawn.map((c) => CAPABILITY_LABEL[c]).join(', ')}: sözleşme artık izin
              vermiyor.
            </dd>
          </div>
        )}
        <div>
          <dt>Onay</dt>
          <dd className="tnum">
            {absolute(record.approvedAt)} · sözleşme sürümü {record.contractVersion}
          </dd>
        </div>
      </dl>
      {confirming ? (
        <div className="intg-confirm" role="group" aria-label="Güveni geri al">
          <p>
            Yeni olaylar durum ve bildirim üretmez. Bu yapılandırmanın oturumları son bilinen
            durumda kalır; açık bildirimler silinmez. Hook dosyalarına dokunulmaz.
          </p>
          <div className="intg-acts">
            <Button size="sm" variant="primary" disabled={busy} onClick={onRevoke}>
              Güveni geri al
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setConfirming(false)}>
              Vazgeç
            </Button>
          </div>
        </div>
      ) : (
        <div className="intg-acts">
          <Button size="sm" disabled={busy} onClick={() => setConfirming(true)}>
            Güveni geri al…
          </Button>
        </div>
      )}
    </article>
  );
}

/**
 * Minimal panel trust screen (DECISIONS §11, DESKTOP.md "PanelTrust"). The user checks a
 * configuration, declares its surface and picks contract-allowed events. It never installs,
 * repairs or edits hooks; only configuration ids leave the UI, never paths.
 */
export function Integrations({ state }: { state: TrustState }) {
  const { trust, error, reload, apply } = state;
  const { show } = useToast();
  const [busy, setBusy] = useState(false);
  const candidatesId = useId();
  const recordsId = useId();

  const run = async (request: () => Promise<TrustView>, done?: string) => {
    setBusy(true);
    const failure = await apply(request);
    setBusy(false);
    const message = failure ?? done;
    if (message) show(message);
  };

  if (!trust) {
    return error ? (
      <EmptyState
        title="Entegrasyonlar okunamadı."
        action={
          <Button size="sm" onClick={() => void reload()}>
            Yeniden dene
          </Button>
        }
      >
        {error}
      </EmptyState>
    ) : null;
  }

  return (
    <div className="intg">
      <p className="intg-lead">
        Klauvie bir yapılandırmanın olaylarından ancak sen onaylarsan durum ve bildirim üretir. Bu
        ekran hook kurmaz, onarmaz ve hook dosyalarını değiştirmez.
      </p>
      {trust.loadFailed && (
        <p className="intg-health intg-warn" role="alert">
          <Icon icon={CircleAlert} size={16} className="intg-health-icon text-warning" />
          <span>
            <b>Bağlantı onayları okunamadı.</b> Bu çalıştırmada onaylı bağlantı yokmuş gibi
            davranılıyor.
          </span>
        </p>
      )}

      <section aria-labelledby={candidatesId} className="sec">
        <h2 id={candidatesId} className="sec-head">
          Bulunan yapılandırmalar
          <span className="sec-count tnum">{trust.candidates.length}</span>
        </h2>
        {trust.candidates.length === 0 ? (
          <p className="sec-line">
            Bu bilgisayarda Claude Code veya Codex yapılandırması bulunamadı.
          </p>
        ) : (
          <ul className="list">
            {trust.candidates.map((candidate) => {
              const ref = {
                provider: candidate.provider,
                configurationId: candidate.configurationId,
              };
              return (
                <li key={`${candidate.provider}:${candidate.configurationId}`}>
                  <CandidateCard
                    candidate={candidate}
                    busy={busy}
                    onCheck={() => void run(() => api.checkPanelTrust(ref))}
                    onApprove={(surface, capabilities) =>
                      void run(
                        () => api.approvePanelTrust({ ...ref, surface, capabilities }),
                        'Bağlantı onaylandı.',
                      )
                    }
                  />
                </li>
              );
            })}
          </ul>
        )}
      </section>

      <section aria-labelledby={recordsId} className="sec">
        <h2 id={recordsId} className="sec-head">
          Onaylı bağlantılar
          <span className="sec-count tnum">{trust.records.length}</span>
        </h2>
        {trust.records.length === 0 ? (
          <p className="sec-line">Henüz onaylı bağlantı yok.</p>
        ) : (
          <ul className="list">
            {trust.records.map((record) => (
              <li key={`${record.provider}:${record.configurationId}`}>
                <RecordCard
                  record={record}
                  busy={busy}
                  onRevoke={() =>
                    void run(
                      () =>
                        api.revokePanelTrust({
                          provider: record.provider,
                          configurationId: record.configurationId,
                        }),
                      'Güven geri alındı.',
                    )
                  }
                />
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}

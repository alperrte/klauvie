import { useId, useState, type FormEvent, type RefObject } from 'react';

import type { Capability, Surface, TrustCandidateView, TrustRecordView } from '../../api/types';
import { useI18n } from '../../i18n';
import { surfaceLabel } from '../dashboard/actions';
import { Button } from '../ui';
import { capabilityLabel } from './capabilities';

const SURFACES: readonly Surface[] = ['vsCodePanel', 'cli'];

/** Where the configuration is used and which of its events Klauvie may use. Nothing is preselected. */
export function ApprovalForm({
  candidate,
  current,
  busy,
  firstRef,
  onApprove,
  onCancel,
}: {
  candidate: TrustCandidateView;
  /** The valid approval being updated. Only what it already covers starts selected. */
  current: TrustRecordView | null;
  busy: boolean;
  /** Gets the first choice, for a dialog that puts focus there. */
  firstRef?: RefObject<HTMLInputElement | null>;
  onApprove: (surface: Surface, capabilities: Capability[]) => void;
  onCancel: () => void;
}) {
  const i18n = useI18n();
  const { t } = i18n;
  const id = useId();
  const approvedOn = (value: Surface | null): ReadonlySet<Capability> =>
    new Set(current && value === current.surface ? current.selected : []);
  const [surface, setSurface] = useState<Surface | null>(current?.surface ?? null);
  const [chosen, setChosen] = useState(() => approvedOn(surface));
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
    setChosen(approvedOn(next)); // Nothing the user has not approved there is ever preselected.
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
    <form className="intg-form" onSubmit={submit} aria-label={t('integrations.form.label')}>
      <fieldset>
        <legend>{t('integrations.form.surfaceLegend')}</legend>
        {SURFACES.map((value, index) => (
          <label key={value} className="intg-choice">
            <input
              ref={index === 0 ? firstRef : undefined}
              type="radio"
              name={`${id}-surface`}
              value={value}
              checked={surface === value}
              onChange={() => choose(value)}
            />
            {surfaceLabel(i18n, value)}
          </label>
        ))}
      </fieldset>
      {surface && (
        <fieldset>
          <legend>{t('integrations.form.eventsLegend')}</legend>
          {allowed.length === 0 && (
            <p className="intg-note">{t('integrations.form.noneVerified')}</p>
          )}
          {allowed.map((capability) => (
            <label key={capability} className="intg-choice">
              <input
                type="checkbox"
                checked={chosen.has(capability)}
                onChange={() => toggle(capability)}
              />
              {capabilityLabel(t, capability)}
            </label>
          ))}
          {pending.length > 0 && (
            <ul className="intg-pending" aria-label={t('integrations.form.pendingLabel')}>
              {pending.map((capability) => (
                <li key={capability}>
                  {capabilityLabel(t, capability)} ·{' '}
                  <span>{t('integrations.form.pendingItem')}</span>
                </li>
              ))}
            </ul>
          )}
        </fieldset>
      )}
      <p className="intg-note">{t('integrations.form.note')}</p>
      <div className="intg-acts">
        <Button type="submit" size="sm" variant="primary" disabled={!ready}>
          {candidate.trusted ? t('integrations.form.update') : t('integrations.form.approve')}
        </Button>
        <Button size="sm" variant="ghost" onClick={onCancel}>
          {t('integrations.cancel')}
        </Button>
      </div>
    </form>
  );
}

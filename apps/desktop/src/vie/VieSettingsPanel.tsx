import { Volume2 } from 'lucide-react';
import { Fragment, useEffect, useId, useRef, useState, type ReactNode } from 'react';

import fallbackSrc from '../assets/vie/vie-fallback.webp';
import { Button } from '../components/ui/Button';
import { useI18n } from '../i18n';
import { useReducedMotion } from '../lib/useReducedMotion';
import { motionRules } from './director';
import {
  VIE_ACTIVITIES,
  cleanNickname,
  setVieSettings,
  useVieSettings,
  type VieSettings,
} from './settings';
import { VieDemoList } from './VieDemoList';
import { hasVoice, previewSpeech, type Speech } from './voice';

type Flag = 'voice' | 'easterEggs' | 'mouseTracking' | 'reducedMotion' | 'threeD';

const FLAGS: readonly { flag: Flag; hint: boolean }[] = [
  { flag: 'voice', hint: true },
  { flag: 'easterEggs', hint: false },
  { flag: 'mouseTracking', hint: true },
  { flag: 'reducedMotion', hint: true },
  { flag: 'threeD', hint: true },
];

function Switch({
  checked,
  onChange,
  label,
  hint,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  hint: ReactNode;
}) {
  const hintId = useId();
  return (
    <label className="vset-switch">
      <span className="vset-switch-text">
        <span>{label}</span>
        {hint ? (
          <span id={hintId} className="vset-hint">
            {hint}
          </span>
        ) : null}
      </span>
      <input
        type="checkbox"
        role="switch"
        checked={checked}
        aria-describedby={hint ? hintId : undefined}
        onChange={(event) => onChange(event.target.checked)}
      />
    </label>
  );
}

/**
 * Vie's personal settings (design/VIE_SETTINGS.md §1–§4), shown in the side panel. Every change
 * applies at once, in this window and the popup, and stays on this computer only.
 *
 * The screen follows VIE_SETTINGS.md §6 in the app's tokens; its final design is not approved yet.
 */
export function VieSettingsPanel() {
  const { t } = useI18n();
  const settings = useVieSettings();
  const systemReduced = useReducedMotion();
  const nicknameId = useId();
  const nicknameHintId = useId();
  const activityName = useId();
  // What the user is typing while the field has focus; the stored nickname is its cleaned form
  // (empty falls back to the default), shown again once the field loses focus.
  const [draft, setDraft] = useState<string | null>(null);

  const set = (patch: Partial<VieSettings>) => setVieSettings(patch);
  const greeting = t('desk.greeting', { nickname: settings.nickname });

  return (
    <div className="vset">
      <figure className="vset-hero">
        {/* A still picture: the drawer never starts a second 3D renderer. */}
        <img className="vset-vie" src={fallbackSrc} alt="" draggable={false} />
        <figcaption className="vset-hero-text">
          <span className="vset-slogan">{t('vieSettings.slogan')}</span>
          <span className="vset-bubble" aria-live="polite">
            <span className="sr-only">{t('vieSettings.preview')}: </span>
            {greeting}
          </span>
        </figcaption>
      </figure>

      <section className="vset-group" aria-labelledby={nicknameId}>
        <label id={nicknameId} htmlFor={`${nicknameId}-input`} className="vset-legend">
          {t('vieSettings.nickname')}
        </label>
        <input
          id={`${nicknameId}-input`}
          className="vset-input"
          type="text"
          value={draft ?? settings.nickname}
          maxLength={64}
          autoComplete="off"
          spellCheck={false}
          aria-describedby={nicknameHintId}
          onFocus={() => setDraft(settings.nickname)}
          onBlur={() => setDraft(null)}
          onChange={(event) => {
            setDraft(event.target.value);
            set({ nickname: cleanNickname(event.target.value) });
          }}
        />
        <p id={nicknameHintId} className="vset-hint">
          {t('vieSettings.nicknameHint')}
        </p>
      </section>

      <fieldset className="vset-group">
        <legend className="vset-legend">{t('vieSettings.activity')}</legend>
        <div className="vset-modes">
          {VIE_ACTIVITIES.map((activity) => (
            <label key={activity} className="vset-mode">
              <input
                type="radio"
                name={activityName}
                value={activity}
                checked={settings.activity === activity}
                onChange={() => set({ activity })}
              />
              <span className="vset-mode-name">{t(`vieSettings.activity.${activity}`)}</span>
              <span className="vset-hint">{t(`vieSettings.activity.${activity}Hint`)}</span>
            </label>
          ))}
        </div>
      </fieldset>

      <fieldset className="vset-group">
        <legend className="vset-legend">{t('vieSettings.options')}</legend>
        {FLAGS.map(({ flag, hint }) => (
          <Fragment key={flag}>
            <Switch
              checked={settings[flag]}
              onChange={(next) => set({ [flag]: next })}
              label={t(`vieSettings.${flag}`)}
              hint={
                flag === 'reducedMotion' && systemReduced
                  ? t('vieSettings.systemReduced')
                  : hint
                    ? t(
                        `vieSettings.${flag}Hint` as `vieSettings.${Exclude<Flag, 'easterEggs'>}Hint`,
                      )
                    : null
              }
            />
            {flag === 'voice' ? <VoiceControls /> : null}
          </Fragment>
        ))}
      </fieldset>

      <VieDemoList reduced={motionRules(settings, systemReduced).reduced} />
    </div>
  );
}

/** Volume and the sample line, under the voice switch. The sample plays only on a press. */
function VoiceControls() {
  const { t, percent, locale } = useI18n();
  const settings = useVieSettings();
  const volumeId = useId();
  const statusId = useId();
  const [status, setStatus] = useState('');
  const playing = useRef<Speech | null>(null);
  useEffect(() => () => playing.current?.stop(), []);
  const recordings = hasVoice();
  const value = Math.round(settings.volume * 100);
  const reason = !settings.voice
    ? t('vieSettings.voicePreviewOff')
    : !recordings
      ? t('vieSettings.voicePreviewMissing')
      : null;

  return (
    <div className="vset-voice">
      <div className="vset-volume">
        <label htmlFor={volumeId}>{t('vieSettings.volume')}</label>
        <input
          id={volumeId}
          type="range"
          min={0}
          max={100}
          step={5}
          value={value}
          disabled={!settings.voice}
          aria-valuetext={percent(settings.volume)}
          onChange={(event) => setVieSettings({ volume: Number(event.target.value) / 100 })}
        />
        <output htmlFor={volumeId} className="vset-volume-value">
          {percent(settings.volume)}
        </output>
      </div>
      <div className="vset-sample">
        <Button
          size="sm"
          icon={Volume2}
          disabled={reason !== null}
          aria-describedby={statusId}
          onClick={() => {
            playing.current?.stop();
            const line = previewSpeech({
              locale,
              provider: 'claude',
              line: 'question',
              enabled: settings.voice,
            });
            playing.current = line;
            setStatus(line ? '' : t('vieSettings.voicePreviewBusy'));
          }}
        >
          {t('vieSettings.voicePreview')}
        </Button>
        <span id={statusId} className="vset-hint" role="status">
          {reason ?? status}
        </span>
      </div>
    </div>
  );
}

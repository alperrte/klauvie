import { Volume2 } from 'lucide-react';
import { useEffect, useId, useRef, useState, type ReactNode } from 'react';

import fallbackSrc from '../assets/vie/vie-fallback.webp';
import { Button } from '../components/ui/Button';
import { useI18n } from '../i18n';
import { useReducedMotion } from '../lib/useReducedMotion';
import { motionRules } from './director';
import {
  VIE_ACTIVITIES,
  VOICE_TOPICS,
  cleanNickname,
  setVieSettings,
  useVieSettings,
  type VieActivity,
  type VieSettings,
} from './settings';
import { VieDemoList } from './VieDemoList';
import { hasVoice, previewSpeech, type Speech } from './voice';

// Vie's personal settings (design/VIE_SETTINGS.md §1–§4), as fields the Settings screen places in
// its groups. Every change applies at once, in this window and the popup, and stays on this
// computer only.

export type VieFlag = 'voice' | 'easterEggs' | 'mouseTracking' | 'reducedMotion' | 'threeD';

/** A plain checkbox drawn as a switch, with its label and an optional hint. */
export function SettingSwitch({
  checked,
  onChange,
  label,
  hint,
  disabled,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  hint?: ReactNode;
  disabled?: boolean;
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
        disabled={disabled}
        aria-describedby={hint ? hintId : undefined}
        onChange={(event) => onChange(event.target.checked)}
      />
    </label>
  );
}

/** One of Vie's on/off settings. Reduce motion says so when the system already asks for it. */
export function VieFlagSwitch({ flag }: { flag: VieFlag }) {
  const { t } = useI18n();
  const settings = useVieSettings();
  const systemReduced = useReducedMotion();
  const hint =
    flag === 'reducedMotion' && systemReduced
      ? t('vieSettings.systemReduced')
      : flag === 'easterEggs'
        ? null
        : t(`vieSettings.${flag}Hint`);
  return (
    <SettingSwitch
      checked={settings[flag]}
      onChange={(next) => setVieSettings({ [flag]: next } as Partial<VieSettings>)}
      label={t(`vieSettings.${flag}`)}
      hint={hint}
    />
  );
}

/** The still Vie with the slogan and a live greeting, then the nickname field. */
export function VieNicknameField() {
  const { t } = useI18n();
  const settings = useVieSettings();
  const greeting = t('desk.greeting', { nickname: settings.nickname });

  return (
    <>
      <figure className="vset-hero">
        {/* A still picture: the settings never start a second 3D renderer. */}
        <img className="vset-vie" src={fallbackSrc} alt="" draggable={false} />
        <figcaption className="vset-hero-text">
          <span className="vset-slogan">{t('vieSettings.slogan')}</span>
          <span className="vset-bubble" aria-live="polite">
            <span className="sr-only">{t('vieSettings.preview')}: </span>
            {greeting}
          </span>
        </figcaption>
      </figure>
      <VieNicknameInput />
    </>
  );
}

/** What Vie calls the user. */
export function VieNicknameInput() {
  const { t } = useI18n();
  const { nickname } = useVieSettings();
  const nicknameId = useId();
  const nicknameHintId = useId();
  // What the user is typing while the field has focus; the stored nickname is its cleaned form
  // (empty falls back to the default), shown again once the field loses focus.
  const [draft, setDraft] = useState<string | null>(null);

  return (
    <div className="vset-group">
      <label htmlFor={nicknameId} className="vset-legend">
        {t('vieSettings.nickname')}
      </label>
      <input
        id={nicknameId}
        className="vset-input"
        type="text"
        value={draft ?? nickname}
        maxLength={64}
        autoComplete="off"
        spellCheck={false}
        aria-describedby={nicknameHintId}
        onFocus={() => setDraft(nickname)}
        onBlur={() => setDraft(null)}
        onChange={(event) => {
          setDraft(event.target.value);
          setVieSettings({ nickname: cleanNickname(event.target.value) });
        }}
      />
      <p id={nicknameHintId} className="vset-hint">
        {t('vieSettings.nicknameHint')}
      </p>
    </div>
  );
}

/** Calm, Balanced or Playful, as three small cards. `onPick` lets a screen answer the choice. */
export function VieActivityField({ onPick }: { onPick?: (activity: VieActivity) => void }) {
  const { t } = useI18n();
  const settings = useVieSettings();
  const name = useId();
  return (
    <fieldset className="vset-group">
      <legend className="vset-legend">{t('vieSettings.activity')}</legend>
      <div className="vset-modes">
        {VIE_ACTIVITIES.map((activity) => (
          <label key={activity} className="vset-mode">
            <input
              type="radio"
              name={name}
              value={activity}
              checked={settings.activity === activity}
              onChange={() => {
                setVieSettings({ activity });
                onPick?.(activity);
              }}
            />
            <span className="vset-mode-name">{t(`vieSettings.activity.${activity}`)}</span>
            <span className="vset-hint">{t(`vieSettings.activity.${activity}Hint`)}</span>
          </label>
        ))}
      </div>
    </fieldset>
  );
}

/**
 * Volume, what Vie speaks about and the sample line, under the voice switch. The sample plays only
 * on a press.
 */
export function VoiceControls() {
  const { t, percent, locale } = useI18n();
  const settings = useVieSettings();
  const volumeId = useId();
  const statusId = useId();
  const [status, setStatus] = useState('');
  const playing = useRef<Speech | null>(null);
  useEffect(() => () => playing.current?.stop(), []);
  const recordings = hasVoice();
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
          value={Math.round(settings.volume * 100)}
          disabled={!settings.voice}
          aria-valuetext={percent(settings.volume)}
          onChange={(event) => setVieSettings({ volume: Number(event.target.value) / 100 })}
        />
        <output htmlFor={volumeId} className="vset-volume-value">
          {percent(settings.volume)}
        </output>
      </div>
      <fieldset className="vset-topics">
        <legend className="vset-sublegend">{t('vieSettings.voiceTopics')}</legend>
        {VOICE_TOPICS.map((topic) => (
          <SettingSwitch
            key={topic}
            checked={settings[topic]}
            disabled={!settings.voice}
            onChange={(next) => setVieSettings({ [topic]: next } as Partial<VieSettings>)}
            label={t(`vieSettings.${topic}`)}
          />
        ))}
      </fieldset>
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

/** "Try the animations" in the side panel of the Sessions screen, next to the desk Vie. */
export function VieDemoPanel() {
  const settings = useVieSettings();
  const systemReduced = useReducedMotion();
  return (
    <div className="vset">
      <VieDemoList reduced={motionRules(settings, systemReduced).reduced} />
    </div>
  );
}

// Vie's three lines in the first setup (KL-016C): the greeting on the first screen, and one closing
// line on the last. Which closing line fits is the last screen's decision; "verified" and "ready"
// share a receipt, so one setup never says both.
//
// Each is said once per setup: going back, a re-render or a restart of the app does not repeat it.
// Only setting Klauvie up again on purpose (`forgetSetupLines`) does.
import type { Receipt } from '../api/types';
import type { Locale } from '../i18n';
import { shared } from './announcer';
import { getVieSettings } from './settings';
import {
  forgetVoiced,
  markVoiced,
  playRecording,
  wasVoiced,
  type SetupLine,
  type Speech,
} from './voice';

const RECEIPTS: Record<SetupLine, Receipt> = {
  setup_welcome: 'setup:welcome',
  setup_verified: 'setup:end',
  setup_ready: 'setup:end',
};

let playing: { line: SetupLine; locale: Locale; speech: Speech } | null = null;

function play(line: SetupLine, locale: Locale): Speech | null {
  const speech = playRecording(`vie_${locale}_${line}`);
  if (!speech) return null;
  const mine = { line, locale, speech };
  playing = mine;
  void speech.done.then(() => {
    if (playing === mine) playing = null;
  });
  return shared(speech);
}

/** Starts a setup line unless this setup has heard it. It replaces an earlier one still playing. */
export function saySetupLine(line: SetupLine, locale: Locale): Speech | null {
  const receipt = RECEIPTS[line];
  if (!getVieSettings().voice || wasVoiced(receipt)) return null;
  playing?.speech.stop();
  const speech = play(line, locale);
  if (speech) markVoiced(receipt);
  return speech;
}

/** The language changed in the middle of a line: it starts over in the new one. */
export function translateSetupLine(locale: Locale): Speech | null {
  if (!playing || playing.locale === locale) return null;
  const { line, speech } = playing;
  speech.stop();
  return play(line, locale);
}

/** The setup is left: a greeting ends with it, a closing line may finish over the dashboard. */
export function leaveSetup(): void {
  if (playing?.line === 'setup_welcome') playing.speech.stop();
}

/** The user sets Klauvie up again: Vie greets again. */
export function forgetSetupLines(): void {
  forgetVoiced(Object.values(RECEIPTS));
}

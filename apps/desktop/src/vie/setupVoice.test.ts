import { beforeEach, expect, it, vi } from 'vitest';

import { setVieSettings } from './settings';
import type { Speech } from './voice';

const playRecording = vi.hoisted(() => vi.fn());
vi.mock('./voice', async (original) => ({ ...(await original<object>()), playRecording }));

import { forgetSetupLines, leaveSetup, saySetupLine, translateSetupLine } from './setupVoice';

let lines: { name: string; stop: () => void }[];
const names = () => lines.map(({ name }) => name);
const stopped = () => lines.map(({ stop }) => vi.mocked(stop).mock.calls.length > 0);

beforeEach(async () => {
  for (const { stop } of lines ?? []) stop();
  await Promise.resolve();
  window.localStorage.clear();
  lines = [];
  playRecording.mockReset();
  playRecording.mockImplementation((name: string): Speech => {
    let finish: () => void = () => undefined;
    const done = new Promise<void>((resolve) => (finish = resolve));
    const stop = vi.fn(() => finish());
    lines.push({ name, stop });
    return { durationMs: 1_000, level: () => 0, stop, done };
  });
});

it('greets once per setup, and again only after a deliberate restart', () => {
  expect(saySetupLine('setup_welcome', 'tr')).not.toBeNull();
  expect(saySetupLine('setup_welcome', 'tr')).toBeNull();
  expect(names()).toEqual(['vie_tr_setup_welcome']);
  forgetSetupLines();
  expect(saySetupLine('setup_welcome', 'en')).not.toBeNull();
});

it('never says both closing lines in one setup', () => {
  saySetupLine('setup_ready', 'en');
  expect(saySetupLine('setup_verified', 'en')).toBeNull();
  expect(names()).toEqual(['vie_en_setup_ready']);
});

it('is silent with the voice off, and may still speak once it is on', () => {
  setVieSettings({ voice: false });
  expect(saySetupLine('setup_welcome', 'tr')).toBeNull();
  setVieSettings({ voice: true, voiceSetup: false });
  expect(saySetupLine('setup_welcome', 'tr')).toBeNull();
  setVieSettings({ voiceSetup: true });
  expect(saySetupLine('setup_welcome', 'tr')).not.toBeNull();
});

it('keeps a line that could not start for later', () => {
  playRecording.mockReturnValueOnce(null);
  expect(saySetupLine('setup_welcome', 'tr')).toBeNull();
  expect(saySetupLine('setup_welcome', 'tr')).not.toBeNull();
});

it('starts a running line over in the new language, and only a running one', async () => {
  saySetupLine('setup_welcome', 'tr');
  expect(translateSetupLine('tr')).toBeNull();
  expect(translateSetupLine('en')).not.toBeNull();
  expect(names()).toEqual(['vie_tr_setup_welcome', 'vie_en_setup_welcome']);
  expect(stopped()).toEqual([true, false]);
  lines[1]!.stop();
  await Promise.resolve();
  expect(translateSetupLine('tr')).toBeNull();
});

it('ends the greeting with the setup, but lets a closing line finish', () => {
  saySetupLine('setup_welcome', 'tr');
  leaveSetup();
  expect(stopped()).toEqual([true]);
  saySetupLine('setup_verified', 'tr');
  leaveSetup();
  expect(stopped()).toEqual([true, false]);
});

it('does not let a gesture on the stage cut the sentence', () => {
  saySetupLine('setup_welcome', 'tr')!.stop();
  expect(stopped()).toEqual([false]);
});

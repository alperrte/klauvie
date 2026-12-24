import { expect, test, type Page } from '@playwright/test';

import type { PopupView } from '../src/api/types';
import { centerHistory, populated, trustView } from './fixtures';
import { expectNoAxeViolations, noHorizontalOverflow, open } from './helpers';
import { callsOf, commandsOf, emitEvent, installBackend, type MockSetup } from './tauri-mock';

// KL-014G: the popup window is 556x152 logical pixels (src-tauri/src/popup.rs WIDTH/HEIGHT): the
// panel keeps its 372x124 in the bottom-right corner and Vie stands in the strip left of and above it.
const WINDOW = { width: 556, height: 152 };
const PANEL = { width: 372, height: 124 };

const question: PopupView = {
  id: '11',
  limit: null,
  priority: 'p1',
  kind: 'question',
  provider: 'claude',
  project: 'klauvie',
  more: 0,
};

const setup = (popup: PopupView | null): MockSetup => ({
  dashboard: populated(),
  trust: trustView(),
  history: centerHistory(),
  popup,
});

async function openPopup(page: Page, popup: PopupView | null, vie?: { threeD: boolean }) {
  await page.setViewportSize(WINDOW);
  if (vie) {
    await page.addInitScript((value) => {
      window.localStorage.setItem('klauvie.vie.settings', value);
    }, JSON.stringify(vie));
  }
  await installBackend(page, setup(popup));
  await page.goto('/popup.html');
}

const card = (page: Page) => page.getByRole('region');

/** The card fills the window and nothing inside is cut off (the card clips its overflow). */
async function expectFits(page: Page) {
  // Measure after the slide-in: colours and boxes are final then.
  await card(page).evaluate((el) => Promise.all(el.getAnimations().map((a) => a.finished)));
  const fit = await card(page).evaluate((el) => ({
    clippedX: el.scrollWidth - el.clientWidth,
    clippedY: el.scrollHeight - el.clientHeight,
    width: Math.round(el.getBoundingClientRect().width),
    height: Math.round(el.getBoundingClientRect().height),
  }));
  expect(fit.clippedX).toBeLessThanOrEqual(0);
  expect(fit.clippedY).toBeLessThanOrEqual(0);
  expect(fit.width).toBeLessThanOrEqual(PANEL.width);
  expect(fit.height).toBeLessThanOrEqual(PANEL.height);
}

test.describe('Desktop popup window', () => {
  test('shows the kind, provider and project the backend asks for, in Turkish', async ({
    page,
  }) => {
    await openPopup(page, { ...question, more: 2 });
    await expect(card(page)).toBeVisible();
    await expect(page.getByText('Claude Code bir soru soruyor')).toBeVisible();
    await expect(page.getByText('klauvie', { exact: true })).toBeVisible();
    await expect(page.getByText('+2 bildirim daha bekliyor')).toBeVisible();
    await expect(page.getByRole('alert')).toBeVisible();
  });

  test('never shows the question, options, command or any provider text', async ({ page }) => {
    await openPopup(page, question);
    await expect(card(page)).toBeVisible();
    const text = (await page.locator('body').innerText()).toLowerCase();
    // Those texts exist in the stored history behind the main window; the popup never loads them.
    expect(text).not.toContain('which storage');
    expect(text).not.toContain('npm');
    // KL-014G.1 §7: besides reading the popup, the window only reports whether Vie has settled, so
    // the backend can let clicks through its empty corner. That call carries one flag and no text.
    await expect.poll(() => commandsOf(page)).toContain('popup_settled');
    expect(new Set(await commandsOf(page))).toEqual(new Set(['popup_current', 'popup_settled']));
    for (const call of (await callsOf(page)).filter((c) => c.cmd === 'popup_settled')) {
      expect(Object.keys(call.args ?? {})).toEqual(['settled']);
      expect(typeof (call.args as { settled: unknown }).settled).toBe('boolean');
    }
  });

  test('a review is a status and never says done', async ({ page }) => {
    await openPopup(page, {
      ...question,
      id: '12',
      priority: 'p2',
      kind: 'readyToReview',
      provider: 'codex',
      project: 'notlar-api',
    });
    await expect(page.getByText('Codex incelemeye hazır')).toBeVisible();
    await expect(page.getByRole('status')).toBeVisible();
    expect((await page.locator('body').innerText()).toLowerCase()).not.toMatch(
      /tamamland|bitti|başarı/,
    );
  });

  test('fits the window in Turkish and English with no overflow or violations', async ({
    page,
  }) => {
    // Only the panel is measured. With 3D on it stays hidden while the model compiles, which has
    // no upper limit on a machine without a GPU; the 3D entrance has its own test below.
    const long = { project: 'a-very-long-project-name-for-the-overflow-check', more: 12 };
    await openPopup(page, { ...question, ...long }, { threeD: false });
    await expect(card(page)).toBeVisible();
    await noHorizontalOverflow(page);
    await expectFits(page);
    await expectNoAxeViolations(page);

    await page.evaluate(() => window.localStorage.setItem('klauvie.language', 'en'));
    await page.reload();
    await expect(page.getByText('Claude Code has a question')).toBeVisible();
    await expect(page.getByText('+12 more waiting')).toBeVisible();
    await noHorizontalOverflow(page);
    await expectFits(page);
    await expectNoAxeViolations(page);
  });

  test('every title is readable in full, in Turkish and English', async ({ page }) => {
    // The title is the whole message of a popup: "ready to review" cut to "ready to re…" says
    // nothing. Every kind, both providers, with the longest second and last line.
    const reading = {
      provider: 'claude',
      account: 2,
      periodMinutes: 10_080,
      used: 9_000,
      resetsAt: Date.now() + 77 * 3_600_000,
    } as const;
    const kinds: Pick<PopupView, 'kind' | 'limit'>[] = [
      { kind: 'question', limit: null },
      { kind: 'permission', limit: null },
      { kind: 'otherAttention', limit: null },
      { kind: 'readyToReview', limit: null },
      { kind: 'limitWarning', limit: { ...reading, kind: 'limitWarning' } },
      { kind: 'limitReached', limit: { ...reading, kind: 'limitReached' } },
      { kind: 'limitRenewed', limit: { ...reading, kind: 'limitRenewed' } },
    ];
    await openPopup(page, null, { threeD: false });
    let id = 100;
    for (const language of ['tr', 'en']) {
      await page.evaluate((l) => window.localStorage.setItem('klauvie.language', l), language);
      await page.reload();
      await expect.poll(() => commandsOf(page)).toContain('popup_current');
      for (const { kind, limit } of kinds) {
        id += 1;
        await emitEvent(page, 'popup://update', {
          ...question,
          id: limit ? `limit-${id}` : String(id),
          priority: limit ? 'p2' : 'p1',
          kind,
          limit,
          project: limit ? null : 'a-very-long-project-name-for-the-overflow-check',
          more: 12,
        });
        await expect(page.locator(`.pop[data-kind="${kind}"]`)).toBeVisible();
        const title = page.locator('.pop-title > span').last();
        const cut = await title.evaluate((el) => ({
          text: el.textContent,
          x: Math.max(0, el.scrollWidth - el.clientWidth),
          y: Math.max(0, el.scrollHeight - el.clientHeight),
        }));
        expect(cut, `${language} ${kind}`).toEqual({ text: cut.text, x: 0, y: 0 });
        await expectFits(page);
      }
    }
  });

  test('a pushed update replaces the popup without a reload', async ({ page }) => {
    await openPopup(page, null);
    await expect(card(page)).toHaveCount(0);
    await emitEvent(page, 'popup://update', question);
    await expect(page.getByText('Claude Code bir soru soruyor')).toBeVisible();
    await emitEvent(page, 'popup://update', { ...question, id: '13', kind: 'permission' });
    await expect(page.getByText('Claude Code izin istiyor')).toBeVisible();
    // A payload outside the contract is ignored.
    await emitEvent(page, 'popup://update', { ...question, kind: 'done' });
    await expect(page.getByText('Claude Code izin istiyor')).toBeVisible();
  });

  test('buttons send the id only; hovering holds the timer', async ({ page }) => {
    await openPopup(page, question);
    await card(page).hover();
    await page.getByRole('button', { name: "Popup'ı kapat" }).click();
    await page.getByRole('button', { name: 'Bildirimi aç' }).click();
    const calls = (await callsOf(page)).filter((call) => call.cmd.startsWith('popup_'));
    expect(calls).toContainEqual({ cmd: 'popup_hold', args: { id: '11', held: true } });
    expect(calls).toContainEqual({ cmd: 'popup_close', args: { id: '11' } });
    expect(calls).toContainEqual({ cmd: 'popup_open', args: { id: '11' } });
    // Closing or opening a popup never marks anything in the stored history.
    const all = await commandsOf(page);
    expect(all).not.toContain('mark_read');
    expect(all).not.toContain('dismiss');
    expect(all).not.toContain('change_notifications');
  });

  test('goes to the session with the id only, without opening the notification', async ({
    page,
  }) => {
    await openPopup(page, question);
    await page.getByRole('button', { name: 'Oturuma git' }).click();
    await expect.poll(() => commandsOf(page)).toContain('popup_go');
    const calls = await callsOf(page);
    expect(calls.filter((c) => c.cmd === 'popup_go')).toEqual([
      { cmd: 'popup_go', args: { id: '11' } },
    ]);
    // The backend looks the session up, opens it and marks the note; the page asks for no more.
    for (const other of ['popup_open', 'open_session', 'mark_read', 'change_notifications']) {
      expect(calls.map((c) => c.cmd)).not.toContain(other);
    }
  });

  test('every reason a session was not shown is readable in full, in Turkish and English', async ({
    page,
  }) => {
    const reasons = [
      ...[
        'noBridge',
        'noWindow',
        'elsewhere',
        'ambiguous',
        'noAnswer',
        'notFound',
        'notFocused',
        'notOpened',
        'unsupported',
      ].map((reason) => ({ kind: 'session', reason })),
      { kind: 'timeout' },
    ];
    for (const language of ['tr', 'en']) {
      for (const error of reasons) {
        await page.setViewportSize(WINDOW);
        await page.addInitScript((l) => {
          window.localStorage.setItem('klauvie.language', l);
          window.localStorage.setItem('klauvie.vie.settings', '{"threeD":false}');
        }, language);
        await installBackend(page, {
          ...setup({ ...question, more: 12 }),
          failures: { popup_go: error },
        });
        await page.goto('/popup.html');
        await page.getByRole('button', { name: /^(Oturuma git|Go to session)$/ }).click();
        await expect(page.locator('.pop-failed')).toBeVisible();
        await noHorizontalOverflow(page);
        await expectFits(page);
        await expect(
          page.getByRole('button', { name: /^(Oturuma git|Go to session)$/ }),
        ).toBeEnabled();
      }
      await expectNoAxeViolations(page);
    }
  });

  test('reduced motion: a plain fade, no slide', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openPopup(page, question);
    await expect(card(page)).toBeVisible();
    const name = await card(page).evaluate((el) => getComputedStyle(el).animationName);
    expect(name).toBe('pop-fade');
  });

  test('normal motion without 3D: one short slide-in', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    await openPopup(page, question, { threeD: false });
    await expect(card(page)).toBeVisible();
    const style = await card(page).evaluate((el) => {
      const css = getComputedStyle(el);
      return {
        name: css.animationName,
        duration: css.animationDuration,
        count: css.animationIterationCount,
      };
    });
    expect(style).toEqual({ name: 'pop-in', duration: '0.24s', count: '1' });
  });

  test('normal motion with 3D: Vie pulls a question in, so the panel has no slide of its own', async ({
    page,
  }) => {
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    await openPopup(page, question, { threeD: true });
    await expect(card(page)).toBeVisible();
    const usesWebgl = await page.evaluate(
      () => !!document.createElement('canvas').getContext('webgl2'),
    );
    test.skip(!usesWebgl, 'this browser has no WebGL2; the 3D path cannot run here');
    await expect(page.locator('.pop-stage[data-pull]')).toHaveCount(1);
    const name = await card(page).evaluate((el) => getComputedStyle(el).animationName);
    expect(name).toBe('none');
  });
});

test.describe('Opening a popup in the main window', () => {
  const rowOf = (page: Page, receipt: string) => page.locator(`li[data-receipt="${receipt}"]`);

  const drawer = (page: Page) => page.getByRole('complementary', { name: 'Bildirimler' });

  test('opens the history drawer and expands the real notification', async ({ page }) => {
    await open(page, setup(null));
    await expect(page.getByRole('heading', { level: 1 }).first()).toBeVisible();
    await emitEvent(page, 'popup://open', '13');
    await expect(drawer(page)).toBeVisible();
    const row = rowOf(page, '13');
    await expect(row).toBeVisible();
    await expect(row.getByRole('button', { name: /^İçeriği gizle/ })).toHaveAttribute(
      'aria-expanded',
      'true',
    );
    // Opening is navigation only: nothing is read, dismissed or deleted.
    const all = await commandsOf(page);
    expect(all).not.toContain('mark_read');
    expect(all).not.toContain('dismiss');
    expect(all).not.toContain('change_notifications');
  });

  test('switches to the tab that holds the notification and clears the search', async ({
    page,
  }) => {
    await open(page, setup(null));
    await page
      .locator('header.top')
      .getByRole('button', { name: /^Bildirimler/ })
      .click();
    await drawer(page)
      .getByRole('radio', { name: /^Geçmiş/ })
      .click();
    await page.getByRole('searchbox', { name: 'Bildirimlerde ara' }).fill('yokboyle');
    await expect(rowOf(page, '11')).toHaveCount(0);
    await emitEvent(page, 'popup://open', '11');
    await expect(rowOf(page, '11')).toBeVisible();
    await expect(drawer(page).getByRole('radio', { name: /^Yeni/ })).toBeChecked();
    await expect(page.getByRole('searchbox', { name: 'Bildirimlerde ara' })).toHaveValue('');
  });

  test('takes the panel from an open session and from the Integrations screen', async ({
    page,
  }) => {
    await open(page, setup(null));
    await page.getByRole('button', { name: 'klauvie', exact: true }).click();
    await expect(page.getByRole('complementary', { name: 'klauvie' })).toBeVisible();
    await emitEvent(page, 'popup://open', '13');
    await expect(drawer(page)).toBeVisible();
    await expect(page.getByRole('complementary')).toHaveCount(1);

    await page
      .getByRole('navigation', { name: 'Ana gezinme' })
      .getByRole('button', { name: 'Entegrasyonlar' })
      .click();
    await expect(page.getByRole('complementary')).toHaveCount(0);
    await emitEvent(page, 'popup://open', '11');
    await expect(drawer(page)).toBeVisible();
    await expect(rowOf(page, '11')).toBeVisible();
    await expect(page.getByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
  });

  test('the opened notification leads to its own session, not to another of the project', async ({
    page,
  }) => {
    const history = centerHistory().map((item) =>
      item.notification.receipt === '13'
        ? { ...item, notification: { ...item.notification, sessionId: 's-other' } }
        : item,
    );
    await open(page, { ...setup(null), history });
    await emitEvent(page, 'popup://open', '13');
    await rowOf(page, '13')
      .getByRole('button', { name: /^Oturuma git: / })
      .click();
    await expect
      .poll(async () => (await callsOf(page)).filter((c) => c.cmd === 'open_session'))
      .toEqual([
        { cmd: 'open_session', args: { session: { provider: 'claude', sessionId: 's-other' } } },
      ]);
  });

  test('says so when the notification is no longer there', async ({ page }) => {
    await open(page, setup(null));
    await emitEvent(page, 'popup://open', '999');
    await expect(drawer(page)).toBeVisible();
    await expect(page.getByText('Bu bildirim artık listede değil.')).toBeVisible();
  });
});

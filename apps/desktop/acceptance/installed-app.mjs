// Installs the packaged Klauvie on a throwaway Windows computer and uses it like a new user: setup,
// hooks, approvals, notifications, VS Code extension, update over itself, uninstall. Started only by
// .github/workflows/installed-app.yml. It changes the profile of the user who runs it, so it
// refuses to run anywhere but on a GitHub runner.
// `node acceptance/installed-app.mjs <installer> <older bridge .vsix> <folder for screenshots>`
import { chromium } from '@playwright/test';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

import { Editor } from './editor.mjs';
import { maximizeWindow, realClick } from './windows.mjs';

if (process.env.GITHUB_ACTIONS !== 'true' || process.env.RUNNER_ENVIRONMENT !== 'github-hosted') {
  throw new Error('This changes the user profile and runs only on a GitHub-hosted runner.');
}
const [installer, olderBridge, shots] = process.argv.slice(2).map((path) => resolve(path));
const { USERPROFILE: home, LOCALAPPDATA: local, APPDATA: roaming, RUNNER_TEMP: temp } = process.env;
const program = join(local, 'Programs', 'Klauvie');
const app = join(program, 'klauvie-desktop.exe');
const hook = join(program, 'klauvie-hook.exe');
const data = join(local, 'Klauvie', 'data');
const claudeSettings = join(home, '.claude', 'settings.json');
const codexHooks = join(home, '.codex', 'hooks.json');
const DEBUG_PORT = 9333;

let failed = 0;
async function check(name, run) {
  try {
    const note = await run();
    console.log(`PASS  ${name}${note ? `: ${note}` : ''}`);
  } catch (error) {
    failed += 1;
    console.log(
      `FAIL  ${name}: ${String(error?.message ?? error)
        .split('\n')
        .filter((line, at) => at < 6 || line.includes('intercepts'))
        .slice(0, 8)
        .join(' | ')}`,
    );
    await shoot(`fail-${name}`);
    shootScreen(`fail-${name}-screen`);
    // An open dialog would block every check that follows.
    await page?.keyboard.press('Escape').catch(() => {});
  }
}
function assert(condition, message) {
  if (!condition) throw new Error(message);
}
async function until(what, probe, limit = 15_000) {
  const end = Date.now() + limit;
  for (;;) {
    const value = await probe();
    if (value) return value;
    assert(Date.now() < end, `did not happen in ${limit / 1000} s: ${what}`);
    await sleep(200);
  }
}
const powershell = (script) =>
  execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script], {
    encoding: 'utf8',
  }).trim();
const running = (name) =>
  Number(powershell(`@(Get-Process '${name}' -ErrorAction SilentlyContinue).Count`));

// ---- Klauvie's window
let browser;
let page;
// The runner's user is an elevated administrator. WebView2 then takes extra arguments only from
// the computer's policies, never from the environment.
powershell(
  `$key = 'HKLM:\\Software\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments'; New-Item -Force $key | Out-Null; Set-ItemProperty $key 'klauvie-desktop.exe' '--remote-debugging-port=${DEBUG_PORT} --disable-backgrounding-occluded-windows'`,
);
const open = () => spawn(app, { detached: true, stdio: 'ignore' }).unref();
async function start() {
  const before = Date.now();
  open();
  browser = await until('the window opens its page', () =>
    chromium.connectOverCDP(`http://127.0.0.1:${DEBUG_PORT}`).catch(() => null),
  );
  page = await until('the main page', () => pages().find((one) => !one.url().includes('popup')));
  await page.getByRole('button').first().waitFor();
  return `first screen after ${((Date.now() - before) / 1000).toFixed(1)} s`;
}
const pages = () => browser.contexts().flatMap((context) => context.pages());
const popup = () => pages().find((one) => one.url().includes('popup'));
async function stop() {
  await browser?.close().catch(() => {});
  spawnSync('taskkill', ['/im', 'klauvie-desktop.exe', '/f', '/t']);
  await until('Klauvie ends', () => running('klauvie-desktop') === 0);
}
async function shoot(name) {
  const file = join(shots, `${name.replace(/[^a-z0-9]+/gi, '-').slice(0, 60)}.png`);
  await page?.screenshot({ path: file, timeout: 5_000 }).catch(() => {});
}
function shootScreen(name) {
  const file = join(shots, `${name.replace(/[^a-z0-9]+/gi, '-').slice(0, 60)}.png`);
  powershell(
    `Add-Type -AssemblyName System.Windows.Forms, System.Drawing; $b = [Windows.Forms.SystemInformation]::VirtualScreen; $i = New-Object Drawing.Bitmap $b.Width, $b.Height; [Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size); $i.Save('${file}')`,
  );
}
const press = (name, where = page) =>
  where.getByRole('button', { name }).first().click({ timeout: 8_000 });
const heading = (name) => page.getByRole('heading', { level: 1, name }).waitFor({ timeout: 8_000 });
const text = async () => (await page.locator('body').innerText()).replace(/\s*\n\s*/g, ' / ');

// ---- events, through the installed hook program and the entries Klauvie wrote
function send(provider, event, extra = {}) {
  const file = provider === 'claude' ? claudeSettings : codexHooks;
  const written = existsSync(file) ? readFileSync(file, 'utf8') : '';
  const id = new RegExp(`${provider} --configuration ([0-9a-f]{64})`).exec(written)?.[1];
  assert(id, `no hook of Klauvie in ${file}`);
  const session = extra.session_id ?? randomUUID();
  const turn = provider === 'claude' ? 'prompt_id' : 'turn_id';
  const input = {
    session_id: session,
    cwd: projects.first,
    [turn]: randomUUID(),
    hook_event_name: event,
    ...extra,
  };
  const { status, stderr } = spawnSync(hook, [provider, '--configuration', id], {
    input: JSON.stringify(input),
    encoding: 'utf8',
  });
  assert(status === 0, `the hook program ended with ${status}: ${stderr}`);
  return session;
}
const question = {
  tool_name: 'AskUserQuestion',
  tool_use_id: 'ask-1',
  tool_input: {
    questions: [
      {
        question: 'Which colour?',
        header: 'Colour',
        multiSelect: false,
        options: [{ label: 'Blue' }, { label: 'Green' }],
      },
    ],
  },
};
const command = { tool_name: 'Bash', tool_input: { command: 'echo hello' } };

const projects = { first: join(temp, 'first project'), second: join(temp, 'ikinci proje çğş') };
for (const folder of [shots, ...Object.values(projects)]) mkdirSync(folder, { recursive: true });

// Another tool's hook and setting. Klauvie must leave both alone from here to the uninstall.
const foreign = {
  cleanupPeriodDays: 45,
  permissions: { allow: ['Bash(sleep:*)'] },
  hooks: { Stop: [{ hooks: [{ type: 'command', command: 'cmd /c exit 0' }] }] },
};
mkdirSync(join(home, '.claude'), { recursive: true });
writeFileSync(claudeSettings, JSON.stringify(foreign, null, 2));
const foreignStays = () => {
  const now = JSON.parse(readFileSync(claudeSettings, 'utf8'));
  assert(now.cleanupPeriodDays === 45, 'the setting of the user is gone');
  assert(
    JSON.stringify(now.hooks.Stop).includes('cmd /c exit 0'),
    'the hook of another tool is gone',
  );
};

const editor = new Editor({ shots, log: (line) => console.log(`      ${line}`) });
await editor.prepare();
const extensionFolder = (version) =>
  existsSync(join(home, '.vscode', 'extensions', `klauvie.klauvie-bridge-${version}`));

// ---- 1. installation
await check('silent installation', () => {
  const { status } = spawnSync(installer, ['/S']);
  assert(status === 0, `exit code ${status}`);
});
await check('installed files', () => {
  const files = readdirSync(program, { recursive: true }).map(String).sort();
  for (const name of ['klauvie-desktop.exe', 'klauvie-hook.exe', 'klauvie-bridge-0.2.0.vsix']) {
    assert(files.includes(name), `${name} is missing`);
  }
  assert(!files.some((name) => /\.(pdb|map|ts|rs|sqlite3?|key)$/i.test(name)), files.join(', '));
  assert(!existsSync(data), 'the installer already made a data folder');
  return files.join(', ');
});
await check('entry in Windows Settings and the Start menu', () => {
  const entry = powershell(
    "Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*' | ? DisplayName -eq 'Klauvie' | % { \"$($_.DisplayVersion) $($_.InstallLocation)\" }",
  );
  assert(entry.startsWith('0.1.0-beta.2 '), `found: ${entry}`);
  const links = readdirSync(join(roaming, 'Microsoft/Windows/Start Menu/Programs'), {
    recursive: true,
  }).map(String);
  assert(
    links.some((name) => name.endsWith('Klauvie.lnk')),
    'no Start menu entry',
  );
  const startup = powershell(
    "(Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run' -ErrorAction SilentlyContinue).PSObject.Properties.Name -match 'klauvie'",
  );
  assert(startup === '' || startup === 'False', 'Klauvie starts with Windows without being asked');
  return entry;
});

// ---- 2. the seven setup steps
await check('first start', async () => {
  const note = await start();
  await shoot('1-welcome');
  return `${note}; ${(await text()).slice(0, 120)}`;
});
await check('step 2: a name', async () => {
  await press("Let's go");
  await heading("Let's get to know each other");
  await page.getByRole('textbox').fill('Deniz');
  await press('Continue');
});
await check('step 3: finds the installed programs', async () => {
  await heading("Let's look around your setup");
  await sleep(1_500);
  await shoot('3-setup');
  return text();
});
await check('step 4: hooks only after agreeing', async () => {
  await press('Continue');
  await heading("Let's get the connections ready");
  assert(!existsSync(codexHooks), 'a hook was written without a question');
  await shoot('4-connections');
  for (const file of [claudeSettings, codexHooks]) {
    await press(/^Add hook/);
    await press('Update file');
    await until(`${file} names the hook program`, () =>
      existsSync(file) ? readFileSync(file, 'utf8').includes('klauvie-hook.exe') : false,
    );
  }
  foreignStays();
});
await check('step 4: the VS Code extension can be declined', async () => {
  await press('Add to VS Code…');
  const dialog = page.getByRole('alertdialog');
  await press('Cancel', dialog);
  await dialog.waitFor({ state: 'hidden', timeout: 8_000 });
  assert(!extensionFolder('0.2.0'), 'added without a yes');
});
await check('step 4: adds the VS Code extension', async () => {
  await press('Add to VS Code…');
  await shoot('4-bridge');
  await press('Add extension');
  await until('VS Code has the extension', () => extensionFolder('0.2.0'), 60_000);
  await sleep(1_000);
  return text();
});
async function approveAll() {
  for (const provider of ['Claude Code', 'Codex']) {
    await press(new RegExp(`^Choose events for ${provider}`));
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('radio', { name: 'VS Code panel' }).check();
    for (const box of await dialog.getByRole('checkbox').all()) {
      if ((await box.isEnabled()) && !(await box.isChecked())) await box.check();
    }
    await shoot(`5-approve-${provider}`);
    await press(/^Approve/, dialog);
    await dialog.waitFor({ state: 'hidden', timeout: 8_000 });
  }
}
await check('step 5: approvals', async () => {
  await press(/^(Continue|Skip for now)$/);
  await heading('Permissions are up to you');
  await shoot('5-permissions');
  const choices = page.getByRole('button', { name: /^Choose events for/ });
  assert((await choices.count()) === 0, 'asks for an approval before anything has arrived');
  send('claude', 'Stop');
  send('codex', 'Stop');
  await until('both can be approved', async () => (await choices.count()) === 2, 30_000);
  await approveAll();
});
await check('step 6: a real event proves the connection', async () => {
  await press('Continue');
  await heading("Let's check your connections");
  send('claude', 'UserPromptSubmit');
  send('codex', 'UserPromptSubmit');
  await until(
    'both are verified live',
    async () => (await page.getByText('Verified live since opening').count()) === 2,
  );
  await shoot('6-verified');
});
await check('step 7 and the dashboard', async () => {
  await press('Continue');
  await until('the last step', async () => /work together, Deniz!/.test(await text()));
  await shoot('7-ready');
  await press('Open Klauvie');
  await heading('Sessions');
  await shoot('8-dashboard');
});
// A failure above must not hide what the checks below have to say.
if (await page.getByRole('button', { name: 'Skip setup' }).isVisible()) await press('Skip setup');

// ---- 3. notifications
const nav = (name) => press(new RegExp(`^${name}`), page.getByRole('navigation').first());
const rows = () => page.locator('.crow');
/** Opens the notifications at the tab "New" or "Earlier". */
async function openNotifications(tab) {
  await nav('Sessions');
  const bell = page.locator('header.top').getByRole('button', { name: /^Notifications/ });
  if ((await bell.getAttribute('aria-expanded')) !== 'true') await bell.click();
  const drawer = page.getByRole('complementary', { name: 'Notifications' });
  await drawer.getByRole('radio', { name: new RegExp(`^${tab},`) }).click();
  await sleep(700); // The rows of the other tab stay until the new ones have come.
}
const isOpen = () => running('klauvie-desktop') > 0;
/** The window's own close button. */
const closeWindow = () =>
  powershell(
    '(Get-Process klauvie-desktop | ? MainWindowHandle -ne 0 | % { $_.CloseMainWindow() }) -contains $true',
  );
await check('dashboard shows a question, a permission and a review', async () => {
  const cwd = projects.second;
  send('claude', 'PreToolUse', { ...question, cwd });
  send('claude', 'PermissionRequest', { ...command, cwd });
  send('codex', 'Stop', { cwd });
  for (const words of ['Waiting for your answer', 'Waiting for permission', 'Ready to review']) {
    await until(words, async () => (await text()).includes(words));
  }
  assert(
    (await text()).includes(basename(cwd)),
    'the project name with Turkish letters is missing',
  );
  await shoot('9-three-cards');
  return text();
});
await check('notification centre', async () => {
  await openNotifications('New');
  await until('three notifications', async () => (await rows().count()) === 3);
  await shoot('10-notifications');
  await press(/^Mark as read:/);
  await until('two new ones', async () => (await rows().count()) === 2);
  await openNotifications('Earlier');
  await until('the one that was read', async () => (await rows().count()) === 1);
});
await check('closing the window keeps Klauvie in the tray, with popups', async () => {
  closeWindow();
  await sleep(1_500);
  assert(isOpen(), 'Klauvie ended');
  send('claude', 'PreToolUse', { ...question, cwd: projects.second });
  const shown = await until('a popup', () => popup());
  await shown.getByText('Claude Code has a question').waitFor({ timeout: 8_000 });
  const words = (await shown.locator('body').innerText()).replace(/\s*\n\s*/g, ' / ');
  assert(!words.includes('Which colour?'), 'the popup shows the question itself');
  await shown.screenshot({ path: join(shots, '11-popup.png') });
  shootScreen('11-popup-screen');
  await press('Close popup', shown);
  return words;
});
await check('starting it again shows the same window', async () => {
  open();
  await until('the window is back', () =>
    page.evaluate(() => document.visibilityState === 'visible'),
  );
  await sleep(1_000);
  assert(running('klauvie-desktop') === 1, 'a second Klauvie runs');
});

// ---- 4. settings
const settings = async (section) => {
  await nav('Settings');
  await press(section, page.getByRole('navigation', { name: 'Settings sections' }));
};
const plugin = join(home, '.claude', 'skills', 'klauvie-limits');
async function limits(on) {
  await settings('Integrations');
  await press(on ? 'Turn on limits…' : 'Turn off limits…');
  if (on) {
    await page
      .getByRole('alertdialog')
      .getByText(/experimental/i)
      .first()
      .waitFor({ timeout: 8_000 });
    await shoot('12-limits');
  }
  await press(on ? 'Add plugin' : 'Remove plugin');
  await until(on ? 'the plugin is there' : 'the plugin is gone', () => existsSync(plugin) === on);
}
await check('Claude limits are off, and go on and off by hand', async () => {
  assert(!existsSync(plugin), 'the plugin was added without a question');
  await limits(true);
  await limits(false);
  await limits(true);
});
async function language(name) {
  await page.locator('.select-trigger').first().click();
  await page.getByRole('option', { name }).click();
}
await check('language', async () => {
  await settings('General');
  await language('Türkçe');
  await until('Turkish texts', async () => (await text()).includes('Ayarlar'));
  await shoot('13-turkish');
  await language('English');
  await until('English texts', async () => (await text()).includes('Settings'));
});

// ---- 5. VS Code
const bridgeFolder = join(local, 'Klauvie', 'bridge', 'windows');
const windows = () =>
  (existsSync(bridgeFolder) ? readdirSync(bridgeFolder) : []).map((name) =>
    JSON.parse(readFileSync(join(bridgeFolder, name), 'utf8')),
  );
await check('an older Bridge is noticed and replaced', async () => {
  editor.command('--uninstall-extension', 'klauvie.klauvie-bridge');
  editor.command('--install-extension', olderBridge);
  await page.reload();
  await settings('Integrations');
  await page.getByText(/An old version is installed/).waitFor({ timeout: 30_000 });
  await shoot('14-old-bridge');
  await press('Update…');
  await press('Update extension');
  await until('0.2.0', () => extensionFolder('0.2.0'), 60_000);
  await page.getByText(/^(Installed|Updated)[.,]/).waitFor({ timeout: 30_000 });
  return editor.command('--list-extensions', '--show-versions').replace(/\s+/g, ' ');
});
await check('two VS Code windows report to Klauvie', async () => {
  await editor.open(projects.first);
  await editor.open(projects.second);
  await until('two records', () => windows().length === 2, 60_000);
  shootScreen('15-two-windows');
  return JSON.stringify(windows().map(({ folders, providers }) => ({ folders, providers })));
});
const bridgeCard = () => page.locator('.intg-card').filter({ hasText: 'Klauvie Bridge' });
await check('removed in VS Code, and added again while VS Code is open', async () => {
  editor.command('--uninstall-extension', 'klauvie.klauvie-bridge');
  await page.reload();
  await settings('Integrations');
  await sleep(3_000);
  const removed = (await bridgeCard().innerText()).replace(/\n+/g, ' / ');
  // VS Code notes the removal at its next start and deletes the folder at the one after it.
  await editor.leave();
  assert(windows().length === 0, 'records of closed windows are left');
  await editor.open(projects.first);
  await editor.open(projects.second);
  await until(
    'Klauvie notices the removal',
    async () => {
      await page.reload();
      await settings('Integrations');
      await sleep(2_000);
      return page.getByRole('button', { name: 'Add to VS Code…' }).isVisible();
    },
    60_000,
  );
  await press('Add to VS Code…');
  await press('Add extension');
  await page.getByText(/^(Installed|Updated)[.,]/).waitFor({ timeout: 60_000 });
  const talks = await until('records', () => windows().length === 2, 20_000).catch(() => false);
  if (!talks) {
    await editor.reload(projects.first);
    await editor.reload(projects.second);
    await until('records after a reload', () => windows().length === 2, 60_000);
  }
  return `right after removing it: ${removed}; added: ${talks ? 'no reload needed' : 'needed a reload'}`;
});
const notes = (project, words) =>
  rows()
    .filter({ hasText: basename(project) })
    .filter({ hasText: words });
/** Notifications of a project, newest first. One that was opened is under "Earlier". */
const listed = async (tab, project, words) => {
  await openNotifications(tab);
  await notes(project, words).first().waitFor({ timeout: 30_000 });
  return notes(project, words);
};
const REVIEW = 'Ready to review';
const QUESTION = 'Which colour?';
await check('mark all as read', async () => {
  await openNotifications('New');
  await press('Mark all as read');
  await press('Mark all as read', page.getByRole('alertdialog'));
  await until('nothing new', async () => (await rows().count()) === 0);
});
await check('a real Claude Code chat in VS Code reaches Klauvie', async () => {
  await editor.chat(projects.first, 'alpha');
  await listed('New', projects.first, REVIEW).catch((error) => {
    editor.log();
    throw error;
  });
  await shoot('16-real-review');
  return text();
});
await check('a message while a background command runs is not a finish', async () => {
  await openNotifications('New');
  const mine = () => notes(projects.second, REVIEW).count();
  const before = await mine();
  await editor.chat(projects.second, 'epsilon BACKGROUND');
  await until('the card', async () => (await text()).includes('Background work running'), 30_000);
  const since = Date.now();
  await shoot('16-background-work');
  for (let i = 0; i < 10; i += 1) {
    assert((await mine()) === before, 'reported as finished while the command runs');
    await sleep(500);
  }
  await until('one review', async () => (await mine()) > before, 40_000);
  const seconds = ((Date.now() - since) / 1000).toFixed(0);
  await sleep(4_000);
  assert((await mine()) === before + 1, 'more than one notice');
  return `one notice, ${seconds} s after the message`;
});
await check('a question in plain text while a background command runs', async () => {
  await openNotifications('New');
  const ASKED = 'Question';
  const count = (words) => notes(projects.second, words).count();
  const [asked, finished] = [await count(ASKED), await count(REVIEW)];
  await editor.chat(projects.second, 'zeta BACKGROUND WONDER');
  await until('the question', async () => (await count(ASKED)) > asked, 15_000);
  assert((await count(REVIEW)) === finished, 'reported as finished while the command runs');
  assert(!(await text()).includes('Blue or green'), 'the text of the message is shown');
  await shoot('16-question-in-text');
  await until('the review', async () => (await count(REVIEW)) > finished, 40_000);
  await sleep(4_000);
  assert((await count(ASKED)) === asked + 1, 'more than one question');
  assert((await count(REVIEW)) === finished + 1, 'more than one review');
});
await check('a real question from Claude Code reaches Klauvie', async () => {
  await editor.chat(projects.second, 'gamma ASK');
  await listed('New', projects.second, QUESTION);
  await shoot('17-real-question');
});
await check('a second chat in the same project', async () => {
  await editor.chat(projects.first, 'beta');
  await openNotifications('New');
  await until(
    'two reviews',
    async () => (await notes(projects.first, REVIEW).count()) === 2,
    30_000,
  );
});
/** Presses "Go to session" and waits for its result: null, or the reason Klauvie gives. */
async function go(row, project) {
  await editor.behaveAsUsed(basename(project));
  await realClick('Klauvie', row.getByRole('button', { name: /^Go to session/ }));
  await sleep(500);
  await until('an answer', async () => (await row.locator('[role=status]').count()) === 0, 40_000);
  const reason = row.locator('[role=alert]');
  return (await reason.count()) === 0 ? null : reason.innerText();
}
/** Looks for VS Code's own question only after the window had time to come to the front. */
const answered = (project) => sleep(5_000).then(() => editor.answerPermission(project));
async function goAndSee(row, project, words) {
  const asked = answered(project);
  let reason = await go(row, project);
  const prompted = await asked;
  assert(!prompted || prompted.includes(basename(project)), `the wrong window asks: ${prompted}`);
  if (reason && prompted) reason = await go(row, project);
  shootScreen(`18-go-${words}`);
  assert(reason === null, `Klauvie says: ${reason}`);
  const place = editor.front();
  assert(place.project === basename(project), `in front: ${JSON.stringify(place)}`);
  await until(`the chat "${words}" is visible`, () => editor.showsChat(project, words));
  return `${JSON.stringify(place)}${prompted ? '; VS Code asked once whether it may open the link' : ''}`;
}
maximizeWindow('Klauvie');
await check('go to session: the other window', async () =>
  goAndSee((await listed('New', projects.second, QUESTION)).first(), projects.second, 'gamma'),
);
await check('go to session: the first chat of a project with two', async () =>
  goAndSee((await listed('New', projects.first, REVIEW)).last(), projects.first, 'alpha'),
);
await check('go to session: the second chat of that project', async () =>
  goAndSee((await listed('New', projects.first, REVIEW)).first(), projects.first, 'beta'),
);
await check('go to session: a chat that is closed', async () => {
  await editor.closeChat(projects.first, 'beta');
  await sleep(2_000);
  const reason = await go(
    (await listed('Earlier', projects.first, REVIEW)).first(),
    projects.first,
  );
  assert(reason?.startsWith("This chat isn't open right now."), `Klauvie says: ${reason}`);
  return reason;
});
await check('go to session: a project that is closed', async () => {
  editor.close(projects.second);
  await until('one record', () => windows().length === 1);
  const reason = await go(
    (await listed('Earlier', projects.second, QUESTION)).first(),
    projects.second,
  );
  // The window that is still open can only tell that nobody runs the chat.
  assert(reason?.startsWith("This chat isn't open right now."), `Klauvie says: ${reason}`);
  return reason;
});
await check('go to session: the link reaches Codex', async () => {
  const session = await editor.codexThread(projects.first);
  send('codex', 'Stop', { session_id: session });
  const row = (await listed('New', projects.first, REVIEW)).first();
  const asked = answered(projects.first);
  let reason = await go(row, projects.first);
  if ((await asked) && reason) reason = await go(row, projects.first);
  shootScreen('19-codex');
  assert(reason === null, `Klauvie says: ${reason}`);
  // Codex shows a chat only to somebody signed in, and nobody is here.
  return 'Codex takes the link; that it shows the chat needs an account and is not tested';
});
await check('go to session: without the Bridge', async () => {
  editor.command('--uninstall-extension', 'klauvie.klauvie-bridge');
  await editor.reload(projects.first);
  await until('no records', () => windows().length === 0, 30_000);
  const reason = await go(
    (await listed('Earlier', projects.first, REVIEW)).first(),
    projects.first,
  );
  await editor.quit();
  assert(reason?.startsWith('No open VS Code window has'), `Klauvie says: ${reason}`);
  return reason;
});

// ---- 6. restart, update over itself, uninstall
const remembers = async () => {
  await heading('Sessions');
  await openNotifications('Earlier');
  await until('the notifications', async () => (await rows().count()) > 0);
};
await check('after a hard end and a new start everything is there', async () => {
  await stop();
  const note = await start();
  await remembers();
  return note;
});
const install = () => {
  const { status } = spawnSync(installer, ['/S']);
  assert(status === 0, `exit code ${status}`);
};
await check('installing over a running Klauvie', async () => {
  const before = readFileSync(claudeSettings, 'utf8') + readFileSync(codexHooks, 'utf8');
  await browser.close();
  install();
  assert(
    readFileSync(claudeSettings, 'utf8') + readFileSync(codexHooks, 'utf8') === before,
    'the hooks changed',
  );
  assert(existsSync(plugin), 'the limits plugin is gone');
  await stop();
  await start();
  await remembers();
  send('claude', 'Stop', { cwd: projects.second });
});
const uninstall = async (...more) => {
  await stop();
  spawnSync(join(program, 'uninstall.exe'), ['/S', ...more]);
  await until('the program is gone', () => !existsSync(app), 60_000);
  await sleep(1_000);
};
await check('uninstall takes the hooks and the plugin along and leaves the data', async () => {
  await uninstall();
  foreignStays();
  for (const file of [claudeSettings, codexHooks]) {
    const left = existsSync(file) ? readFileSync(file, 'utf8') : '';
    assert(!left.includes('klauvie'), `${file} still names Klauvie`);
  }
  assert(!existsSync(plugin), 'the limits plugin is still there');
  assert(existsSync(data), 'the data is gone');
  return existsSync(program) ? `left in the folder: ${readdirSync(program)}` : 'folder removed';
});
await check('reinstalling finds the data', async () => {
  install();
  await start();
  await remembers();
  await shoot('20-reinstalled');
});
await check('uninstall with "delete my data"', async () => {
  await uninstall('/DELETEAPPDATA');
  assert(!existsSync(data), 'the data is still there');
  foreignStays();
});

await editor.end();
console.log(failed === 0 ? 'All checks passed.' : `${failed} checks failed.`);
// Not `exitCode`: the programs started on the way would keep this process alive.
process.exit(failed === 0 ? 0 : 1);

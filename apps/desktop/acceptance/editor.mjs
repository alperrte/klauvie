// Drives the real VS Code with the real provider extensions on the runner. Claude Code and Codex
// talk to a small server in this process instead of their providers, so no model is used and
// nothing leaves the computer.
import { chromium } from '@playwright/test';
import { execFileSync, spawn } from 'node:child_process';
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { basename, join } from 'node:path';
import { createInterface } from 'node:readline';
import { setTimeout as sleep } from 'node:timers/promises';

import { closeWindow, frontTitle, raiseWindow } from './windows.mjs';

const { USERPROFILE: home, LOCALAPPDATA: local, APPDATA: roaming } = process.env;
const folder = join(local, 'Programs', 'Microsoft VS Code');
const PROJECTS = ['first project', 'ikinci proje çğş'];
const DEBUG_PORT = 9444;
const MODEL_PORT = 9555;
const MODEL_URL = `http://127.0.0.1:${MODEL_PORT}`;

const ASK = {
  type: 'tool_use',
  id: 'toolu_ask',
  name: 'AskUserQuestion',
  input: {
    questions: [
      {
        question: 'Which colour?',
        header: 'Colour',
        multiSelect: false,
        options: [
          { label: 'Blue', description: 'Like the sky' },
          { label: 'Green', description: 'Like a clover' },
        ],
      },
    ],
  },
};

const BACKGROUND = {
  type: 'tool_use',
  id: 'toolu_background',
  name: 'Bash',
  input: { command: 'sleep 20', description: 'Wait', run_in_background: true },
};

/**
 * Answers "ok"; asks a question after ASK and starts a background command after BACKGROUND. With
 * BACKGROUND WONDER it writes a question in plain text while that command runs.
 */
function claudeAnswer(request) {
  // Claude Code adds messages of its own after the one that was typed.
  const answered = request.messages.findLastIndex(({ role }) => role === 'assistant');
  const parts = request.messages
    .slice(answered + 1)
    .flatMap(({ content }) =>
      typeof content === 'string' ? [{ type: 'text', text: content }] : content,
    );
  const typed = parts.map(({ text }) => text ?? '').join('\n');
  const wanted = Object.entries({ ' ASK': ASK, ' BACKGROUND': BACKGROUND }).find(([word]) =>
    typed.includes(word),
  )?.[1];
  const isResult =
    parts.some(({ type }) => type === 'tool_result') || typed.includes('<task-notification>');
  const started = parts.some(({ tool_use_id: id }) => id === BACKGROUND.id);
  if (started && JSON.stringify(request.messages.slice(0, answered)).includes(' WONDER')) {
    return { block: { type: 'text', text: 'Still running. Blue or green?' }, reason: 'end_turn' };
  }
  // Requests without tools only look for a title.
  return wanted && !isResult && request.tools?.length
    ? { block: wanted, reason: 'tool_use' }
    : { block: { type: 'text', text: 'ok' }, reason: 'end_turn' };
}
function claudeStream(request) {
  const { block, reason } = claudeAnswer(request);
  const usage = { input_tokens: 1, output_tokens: 1 };
  const message = { id: 'msg_1', type: 'message', role: 'assistant', model: request.model, usage };
  if (!request.stream) {
    return { ...message, content: [block], stop_reason: reason, stop_sequence: null };
  }
  const delta =
    block.type === 'text'
      ? { type: 'text_delta', text: block.text }
      : { type: 'input_json_delta', partial_json: JSON.stringify(block.input) };
  const empty = block.type === 'text' ? { type: 'text', text: '' } : { ...block, input: {} };
  return [
    { type: 'message_start', message: { ...message, content: [], stop_reason: null } },
    { type: 'content_block_start', index: 0, content_block: empty },
    { type: 'content_block_delta', index: 0, delta },
    { type: 'content_block_stop', index: 0 },
    { type: 'message_delta', delta: { stop_reason: reason, stop_sequence: null }, usage },
    { type: 'message_stop' },
  ];
}
const codexStream = () => {
  const item = {
    type: 'message',
    id: 'msg_1',
    role: 'assistant',
    status: 'completed',
    content: [{ type: 'output_text', text: 'ok', annotations: [] }],
  };
  const usage = { input_tokens: 1, output_tokens: 1, total_tokens: 2 };
  return [
    { type: 'response.created', response: { id: 'resp_1' } },
    { type: 'response.output_item.done', output_index: 0, item },
    { type: 'response.completed', response: { id: 'resp_1', output: [item], usage } },
  ];
};

export class Editor {
  #shots;
  #log;
  #server;
  #browser;
  #trusted = new Set();

  constructor({ shots, log }) {
    this.#shots = shots;
    this.#log = log;
  }

  async prepare() {
    this.#server = createServer((request, response) => {
      let body = '';
      request.on('data', (part) => (body += part));
      request.on('end', () => {
        this.#log(`${request.method} ${request.url}`);
        const claude = request.url.startsWith('/v1/messages') && !request.url.includes('count');
        const codex = request.url.startsWith('/codex/responses');
        if (request.method !== 'POST' || (!claude && !codex)) {
          response.writeHead(404, { 'content-type': 'application/json' }).end('{}');
          return;
        }
        const answer = claude ? claudeStream(JSON.parse(body)) : codexStream();
        if (claude) {
          const { messages, tools = [] } = JSON.parse(body);
          const block = Array.isArray(answer) ? answer[1].content_block : answer.content[0];
          this.#log(
            `  ${messages.map(({ role }) => role).join()}; ${tools.map(({ name }) => name).join()} -> ${block.name ?? 'ok'}`,
          );
        }
        const stream = Array.isArray(answer);
        response.writeHead(200, {
          'content-type': stream ? 'text/event-stream' : 'application/json',
        });
        response.end(
          stream
            ? answer.map((e) => `event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`).join('')
            : JSON.stringify(answer),
        );
      });
    });
    await new Promise((ready) => this.#server.listen(MODEL_PORT, '127.0.0.1', ready));

    const user = join(roaming, 'Code', 'User');
    mkdirSync(user, { recursive: true });
    writeFileSync(
      join(user, 'settings.json'),
      JSON.stringify({
        'security.workspace.trust.enabled': false,
        'workbench.startupEditor': 'none',
        // Windows' own dialogs could not be read or answered from here.
        'window.dialogStyle': 'custom',
        'workbench.welcomePage.experimentalOnboarding': false,
        'chat.disableAIFeatures': true,
        'update.mode': 'none',
        'telemetry.telemetryLevel': 'off',
        'extensions.autoUpdate': false,
        'claudeCode.disableLoginPrompt': true,
        'claudeCode.hideOnboarding': true,
        'claudeCode.environmentVariables': [
          { name: 'ANTHROPIC_BASE_URL', value: MODEL_URL },
          { name: 'ANTHROPIC_API_KEY', value: 'not-a-key' },
          { name: 'CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC', value: '1' },
        ],
      }),
    );
    mkdirSync(join(home, '.codex'), { recursive: true });
    writeFileSync(
      join(home, '.codex', 'config.toml'),
      `model = "test"
model_provider = "local"
[model_providers.local]
name = "local"
base_url = "${MODEL_URL}/codex"
wire_api = "responses"
`,
    );
  }

  /** VS Code's own command line. */
  command(...args) {
    return execFileSync('cmd.exe', ['/d', '/c', join(folder, 'bin', 'code.cmd'), ...args], {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    });
  }

  async #page(project) {
    const end = Date.now() + 40_000;
    for (;;) {
      this.#browser ??= await chromium
        .connectOverCDP(`http://127.0.0.1:${DEBUG_PORT}`)
        .catch(() => undefined);
      for (const page of this.#browser?.contexts().flatMap((one) => one.pages()) ?? []) {
        const title = await page.title().catch(() => '');
        if (title.includes(basename(project))) return page;
      }
      if (Date.now() > end) throw new Error(`no VS Code window for ${basename(project)}`);
      await sleep(300);
    }
  }

  async open(project) {
    spawn(
      join(folder, 'Code.exe'),
      [
        `--remote-debugging-port=${DEBUG_PORT}`,
        // Otherwise a window behind another one stops drawing and cannot be clicked from here.
        '--disable-backgrounding-occluded-windows',
        '--skip-welcome',
        '--new-window',
        project,
      ],
      { detached: true, stdio: 'ignore' },
    ).unref();
    const page = await this.#page(project);
    await page.locator('.monaco-workbench').waitFor({ timeout: 30_000 });
  }

  async #run(project, command) {
    const page = await this.#page(project);
    await page.bringToFront();
    const input = page.locator('.quick-input-widget input[type=text]').first();
    try {
      // Focus inside a chat would swallow the shortcut.
      await page
        .locator('.statusbar')
        .first()
        .click({ position: { x: 300, y: 8 }, timeout: 10_000 });
      await page.keyboard.press('Control+Shift+P');
      await input.waitFor({ timeout: 10_000 });
    } catch (error) {
      await page.screenshot({ path: join(this.#shots, 'fail-command.png') }).catch(() => {});
      throw error;
    }
    await input.fill(`>${command}`);
    await sleep(700);
    await page.keyboard.press('Enter');
  }

  async reload(project) {
    await this.#run(project, 'Developer: Reload Window');
    await sleep(3_000);
  }

  async #frames(project, probe) {
    const page = await this.#page(project);
    const found = [];
    for (const frame of page.frames()) {
      if (await Promise.resolve(probe(frame)).catch(() => false)) found.push(frame);
    }
    return found;
  }

  /** Opens a new Claude Code tab and sends `words` in it. */
  async chat(project, words) {
    await this.#run(project, 'Claude Code: Open in New Tab');
    const box = '[contenteditable]:not([contenteditable=false]), textarea';
    const end = Date.now() + 60_000;
    let frames = [];
    while (frames.length === 0) {
      if (Date.now() > end) {
        const page = await this.#page(project);
        await page.screenshot({ path: join(this.#shots, 'fail-chat.png') });
        const all = page.frames().map((frame) => frame.url().slice(0, 90));
        throw new Error(`no message box; frames: ${JSON.stringify(all)}`);
      }
      await sleep(500);
      frames = await this.#frames(
        project,
        (frame) =>
          frame.url().startsWith('vscode-webview') && frame.locator(box).first().isVisible(),
      );
    }
    const page = await this.#page(project);
    if (!this.#trusted.has(project)) {
      // Claude Code asks once for each folder.
      await page.getByRole('button', { name: 'Trust folder' }).click({ timeout: 30_000 });
      this.#trusted.add(project);
    }
    const input = frames.at(-1).locator(box).first();
    await input.click();
    await page.keyboard.type(words, { delay: 20 });
    // The panel takes a message only once its Claude Code runs.
    for (let i = 0; i < 20 && (await input.innerText()).includes(words); i += 1) {
      await page.keyboard.press('Enter');
      await sleep(1_500);
    }
    await sleep(3_000);
    await page.screenshot({ path: join(this.#shots, `chat-${words}.png`) });
  }

  /** The end of what the Claude Code extension logged. */
  log() {
    const logs = join(roaming, 'Code', 'logs');
    for (const name of readdirSync(logs, { recursive: true }).map(String)) {
      if (!/claude.*\.log$/i.test(name)) continue;
      const lines = readFileSync(join(logs, name), 'utf8').split('\n').slice(-40);
      this.#log(`${name}\n${lines.map((line) => line.slice(0, 300)).join('\n')}`);
    }
  }

  async showsChat(project, words) {
    const shown = await this.#frames(project, (frame) =>
      frame
        .getByText(new RegExp(`^${words}`))
        .first()
        .isVisible(),
    );
    return shown.length > 0;
  }

  async closeChat(project, words) {
    if (!(await this.showsChat(project, words))) throw new Error(`"${words}" is not in front`);
    await this.#run(project, 'View: Close Editor');
  }

  close(project) {
    closeWindow(basename(project));
  }

  async letGo() {
    await this.#browser?.close().catch(() => {});
    this.#browser = undefined;
  }

  /**
   * While this is connected, every window takes itself for the one with the keyboard, and it goes
   * on doing so until it really gets the keyboard and loses it. So each one does, and the one of
   * `project` is not the last.
   */
  async behaveAsUsed(project) {
    if (!this.#browser) return;
    await this.letGo();
    for (const one of [project, ...PROJECTS.filter((other) => other !== project)]) {
      try {
        raiseWindow(one);
      } catch (error) {
        this.#log(error.message);
      }
    }
  }

  /** Asks every window to close, like its own X, and waits until VS Code has ended by itself. */
  async leave() {
    const running = () =>
      execFileSync('tasklist', ['/fi', 'imagename eq Code.exe'], { encoding: 'utf8' }).includes(
        'Code.exe',
      );
    const end = Date.now() + 30_000;
    while (running()) {
      if (Date.now() > end) throw new Error('VS Code did not end by itself');
      try {
        execFileSync('taskkill', ['/im', 'Code.exe'], { stdio: 'ignore' });
      } catch {
        // Its helper processes have no window that could be asked.
      }
      await sleep(1_000);
    }
    await this.letGo();
  }

  async quit() {
    await this.letGo();
    execFileSync('taskkill', ['/im', 'Code.exe', '/f', '/t'], { stdio: 'ignore' });
    await sleep(1_000);
  }

  /** Which window has the keyboard, by its project. */
  front() {
    const title = frontTitle();
    const project = PROJECTS.find((name) => title.includes(name));
    return { project, title };
  }

  /** VS Code asks once whether an extension may open its link. Says yes; tells who asked. */
  async answerPermission(project) {
    await this.#page(project);
    const end = Date.now() + 5_000;
    while (Date.now() < end) {
      // In whichever window it is: one in the wrong window must not stay unnoticed.
      for (const page of this.#browser.contexts().flatMap((one) => one.pages())) {
        const dialog = page.locator('.monaco-dialog-box');
        if (!(await dialog.isVisible().catch(() => false))) continue;
        const title = await page.title();
        this.#log(`${title} asks: ${(await dialog.innerText()).replace(/\s+/g, ' ')}`);
        await page.screenshot({ path: join(this.#shots, 'permission.png') });
        const box = dialog.getByRole('checkbox');
        if (await box.count()) await box.first().click();
        await dialog.getByRole('button', { name: /^Open/ }).first().click();
        return title;
      }
      await sleep(200);
    }
    return null;
  }

  /** A conversation Codex itself stores, made through its documented App Server. */
  async codexThread(project) {
    const child = spawn('cmd.exe', ['/d', '/c', 'codex', 'app-server'], {
      cwd: project,
      stdio: ['pipe', 'pipe', 'ignore'],
    });
    const waiting = new Map();
    let done;
    const finished = new Promise((resolve) => (done = resolve));
    createInterface({ input: child.stdout }).on('line', (line) => {
      const message = JSON.parse(line);
      waiting.get(message.id)?.(message);
      if (message.method === 'turn/completed') done(message);
    });
    let id = 0;
    const ask = (method, params) =>
      new Promise((resolve, reject) => {
        id += 1;
        waiting.set(id, (message) =>
          message.error
            ? reject(new Error(JSON.stringify(message.error)))
            : resolve(message.result),
        );
        child.stdin.write(`${JSON.stringify({ id, method, params })}\n`);
        setTimeout(() => reject(new Error(`${method}: no answer`)), 20_000).unref();
      });
    try {
      await ask('initialize', {
        clientInfo: { name: 'codex_vscode', title: 'test', version: '1.0.0' },
      });
      child.stdin.write(`${JSON.stringify({ method: 'initialized' })}\n`);
      const { thread } = await ask('thread/start', { cwd: project });
      await ask('turn/start', {
        threadId: thread.id,
        input: [{ type: 'text', text: 'delta', text_elements: [] }],
      });
      await Promise.race([finished, sleep(20_000)]);
      this.#log(`Codex thread source: ${JSON.stringify(thread.source)}`);
      return thread.id;
    } finally {
      child.stdin.end();
      setTimeout(() => child.kill(), 1_000).unref();
    }
  }

  async end() {
    this.#server.close();
    this.#server.closeAllConnections();
  }
}

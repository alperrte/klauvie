import { expect, test, type Locator, type Page } from '@playwright/test';

import { richContent, trustView } from './fixtures';
import { open, settleAnimations, withoutVie3d } from './helpers';

/*
 * What only a real browser can answer: the colours of selected text and of the scrollbars as they
 * are painted, and where a line's icon and buttons really sit.
 */

// Playwright hides scrollbars in headless mode; here they are the subject.
test.use({ launchOptions: { ignoreDefaultArgs: ['--hide-scrollbars'] } });

type Rgb = [number, number, number];

/** The colours in a screenshot of the area, most frequent first. */
async function paintedColours(page: Page, clip: Parameters<Page['screenshot']>[0]): Promise<Rgb[]> {
  const png = (await page.screenshot(clip)).toString('base64');
  return page.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = image.width;
    canvas.height = image.height;
    const context = canvas.getContext('2d')!;
    context.drawImage(image, 0, 0);
    const { data: pixels } = context.getImageData(0, 0, canvas.width, canvas.height);
    const counts = new Map<string, number>();
    for (let i = 0; i < pixels.length; i += 4) {
      const key = `${pixels[i]},${pixels[i + 1]},${pixels[i + 2]}`;
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
    return [...counts]
      .sort((a, b) => b[1] - a[1])
      .map(([key]) => key.split(',').map(Number) as [number, number, number]);
  }, png);
}

function luminance([r, g, b]: Rgb): number {
  const [x, y, z] = [r, g, b].map((v) => {
    const s = v / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  }) as Rgb;
  return 0.2126 * x + 0.7152 * y + 0.0722 * z;
}

function contrast(a: Rgb, b: Rgb): number {
  const [low, high] = [luminance(a), luminance(b)].sort((x, y) => x - y) as [number, number];
  return (high + 0.05) / (low + 0.05);
}

const select = (target: Locator) =>
  target.evaluate((element) => window.getSelection()!.selectAllChildren(element));

/** Background and text of a selected line: its most frequent colour and the one furthest from it. */
async function selectedContrast(page: Page, target: Locator) {
  await select(target);
  // Only the first line's text, so no unselected surface is counted.
  const clip = await target.evaluate((element) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    const box = range.getClientRects()[0]!;
    return {
      x: box.x + 1,
      y: box.y + 3,
      width: Math.min(box.width - 2, 120),
      height: box.height - 6,
    };
  });
  const [ground, ...rest] = await paintedColours(page, { clip });
  return { ground: ground!, ratio: Math.max(...rest.map((c) => contrast(ground!, c))) };
}

async function openQuestion(page: Page) {
  await withoutVie3d(page);
  await open(page, { dashboard: richContent(), trust: trustView() });
  await page.getByRole('button', { name: 'klauvie', exact: true }).click();
  await settleAnimations(page);
  return page.getByRole('complementary', { name: 'klauvie' });
}

test('selected text is readable on paper and on the dark interface', async ({ page }) => {
  const drawer = await openQuestion(page);
  const paper = await selectedContrast(page, drawer.locator('.ncontent-lead').first());
  expect(paper.ratio).toBeGreaterThanOrEqual(4.5);
  const dark = await selectedContrast(page, page.getByRole('heading', { level: 1 }));
  expect(dark.ratio).toBeGreaterThanOrEqual(4.5);
  // The mark itself stands out from the surface behind it: dark on paper, light on the dark page.
  expect(luminance(paper.ground)).toBeLessThan(0.15);
  expect(luminance(dark.ground)).toBeGreaterThan(0.5);
});

test('the scrollbar uses the palette and answers hover and press', async ({ page }) => {
  const drawer = await openQuestion(page);
  const body = drawer.locator('.drawer-body');
  const box = await body.evaluate((element) => {
    const { right, top, height } = element.getBoundingClientRect();
    return {
      right,
      top,
      thumb: Math.max(40, (element.clientHeight / element.scrollHeight) * height),
      bar: (element as HTMLElement).offsetWidth - element.clientWidth,
      scrolls: element.scrollHeight > element.clientHeight,
    };
  });
  expect(box.scrolls).toBe(true);
  expect(box.bar).toBe(12);
  const middle = { x: box.right - 6, y: box.top + box.thumb / 2 };
  const colour = async () => {
    const [first] = await paintedColours(page, {
      clip: { x: middle.x - 2, y: middle.y - 5, width: 4, height: 10 },
    });
    return `#${first!.map((v) => v.toString(16).padStart(2, '0')).join('')}`;
  };
  await expect.poll(colour).toBe('#948787');
  await page.mouse.move(middle.x, middle.y);
  await expect.poll(colour).toBe('#b39ad9');
  await page.mouse.down();
  await expect.poll(colour).toBe('#d7c6f6');
  // Dragging still scrolls.
  await page.mouse.move(middle.x, middle.y + 60, { steps: 4 });
  await page.mouse.up();
  expect(await body.evaluate((element) => element.scrollTop)).toBeGreaterThan(0);
});

test('a one-line notice keeps its icon and close button on the line', async ({ page }) => {
  await withoutVie3d(page);
  await open(page, {
    dashboard: {
      ...richContent(),
      pendingSummary: { count: 2 },
      notificationCounts: [
        {
          provider: 'claude',
          kind: { kind: 'readyToReview' },
          priority: 'p2',
          read: false,
          dismissed: false,
          count: 2,
        },
      ],
    },
    trust: trustView(),
  });
  const strip = page.locator('.strip-row').first();
  const middleOf = (target: Locator) =>
    target.evaluate((element) => {
      const { top, height } = element.getBoundingClientRect();
      return top + height / 2;
    });
  const title = strip.locator('.strip-title');
  const line = await middleOf(title);
  expect(Math.abs((await middleOf(strip.locator('.strip-icon'))) - line)).toBeLessThanOrEqual(0.5);
  expect(Math.abs((await middleOf(strip.getByRole('button'))) - line)).toBeLessThanOrEqual(0.5);
});

// Draws the application icon files in src-tauri/icons from the leaf in src/assets/brand/leaf.ts.
// Run it after changing the mark: `npm run icons`. Uses the Playwright browser of the UI tests;
// PLAYWRIGHT_CHANNEL picks an installed one (`chrome`, `msedge`).
import { writeFileSync } from 'node:fs';
import { chromium } from '@playwright/test';
import { LEAF, LEAF_GAP, TURNS } from '../src/assets/brand/leaf.ts';

const ICONS = new URL('../src-tauri/icons/', import.meta.url);
const TILE = '#4a3039';
const BLUSH = '#f5d3c8';
/** Each leaf gets its own tint where there is room to see it, clockwise from the top left. */
const LEAF_TINTS = ['#f3cdd4', '#f7d9c6', '#f4cbb6', '#efc2c4'];
const TINTS_FROM = 48;
/** Tauri takes the first entry of the ICO as the window and tray icon. */
const ICO_SIZES = [32, 16, 20, 24, 40, 48, 64, 128, 256];
/** Windows reads larger ICO entries as PNG, smaller ones as plain bitmaps. */
const PNG_ENTRY_FROM = 256;

const SMALL_TO = 32;

/** Small icons get a larger mark and a gap of two whole pixels, so that the leaves stay apart. */
function drawing(size) {
  const small = size <= SMALL_TO;
  const scale = small ? 0.018 : 0.0166;
  const gap = small ? 1 / (scale * size) : LEAF_GAP;
  const inset = small ? 0 : 0.03;
  const leaves = TURNS.map((turn, index) => {
    const fill = size >= TINTS_FROM ? LEAF_TINTS[index] : BLUSH;
    return `<path d="${LEAF}" fill="${fill}" transform="rotate(${turn}) translate(-${gap} -${gap})"/>`;
  }).join('');
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><rect x="${inset}" y="${inset}" width="${1 - 2 * inset}" height="${1 - 2 * inset}" rx=".23" fill="${TILE}"/><g transform="translate(.5 .5) scale(${scale})">${leaves}</g></svg>\n`;
}

/** RGBA rows, top down, of the drawing at `size` pixels, and the same as a PNG. */
async function render(page, size) {
  const { pixels, png } = await page.evaluate(
    async ([svg, side]) => {
      const image = new Image();
      image.src = `data:image/svg+xml,${encodeURIComponent(svg.replace('<svg ', `<svg width="${side}" height="${side}" `))}`;
      await image.decode();
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = side;
      const context = canvas.getContext('2d');
      context.drawImage(image, 0, 0, side, side);
      return {
        pixels: [...context.getImageData(0, 0, side, side).data],
        png: canvas.toDataURL('image/png').split(',')[1],
      };
    },
    [drawing(size), size],
  );
  return { size, pixels, png: Buffer.from(png, 'base64') };
}

/** One ICO bitmap: header, BGRA rows bottom up, and an empty mask (alpha does its work). */
function bitmap({ size, pixels }) {
  const header = Buffer.alloc(40);
  header.writeUInt32LE(40, 0);
  header.writeInt32LE(size, 4);
  header.writeInt32LE(size * 2, 8);
  header.writeUInt16LE(1, 12);
  header.writeUInt16LE(32, 14);
  const colour = Buffer.alloc(size * size * 4);
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      const from = ((size - 1 - y) * size + x) * 4;
      const [red, green, blue, alpha] = pixels.slice(from, from + 4);
      colour.set([blue, green, red, alpha], (y * size + x) * 4);
    }
  }
  const mask = Buffer.alloc(Math.ceil(size / 32) * 4 * size);
  return Buffer.concat([header, colour, mask]);
}

function ico(images) {
  const head = Buffer.alloc(6 + images.length * 16);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(images.length, 4);
  const bodies = images.map((image) => (image.size >= PNG_ENTRY_FROM ? image.png : bitmap(image)));
  let offset = head.length;
  images.forEach(({ size }, index) => {
    const at = 6 + index * 16;
    head.writeUInt8(size % 256, at);
    head.writeUInt8(size % 256, at + 1);
    head.writeUInt16LE(1, at + 4);
    head.writeUInt16LE(32, at + 6);
    head.writeUInt32LE(bodies[index].length, at + 8);
    head.writeUInt32LE(offset, at + 12);
    offset += bodies[index].length;
  });
  return Buffer.concat([head, ...bodies]);
}

const browser = await chromium.launch({ channel: process.env.PLAYWRIGHT_CHANNEL });
try {
  const page = await browser.newPage();
  const save = (name, data) => writeFileSync(new URL(name, ICONS), data);
  save('app-icon.svg', drawing(1024));
  for (const [name, size] of [
    ['32x32.png', 32],
    ['128x128.png', 128],
    ['128x128@2x.png', 256],
    ['icon.png', 1024],
  ]) {
    save(name, (await render(page, size)).png);
  }
  const images = [];
  for (const size of ICO_SIZES) images.push(await render(page, size));
  save('icon.ico', ico(images));
} finally {
  await browser.close();
}

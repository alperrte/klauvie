import axe from 'axe-core';
import { expect } from 'vitest';

/**
 * Runs axe-core on a rendered component. Colour contrast needs real layout, which jsdom lacks;
 * it is measured on the running app instead. `region` is page-level and skipped for isolated
 * components.
 */
export async function expectNoAxeViolations(container: Element) {
  const results = await axe.run(container, {
    rules: { 'color-contrast': { enabled: false }, region: { enabled: false } },
  });
  expect(results.violations.map((violation) => `${violation.id}: ${violation.help}`)).toEqual([]);
}

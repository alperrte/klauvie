import '@testing-library/jest-dom/vitest';
import { cleanup } from '@testing-library/react';
import { afterEach, beforeEach } from 'vitest';

import { setLanguagePreference } from '../i18n';

// Existing expectations are written in Turkish; tests that need another language set it
// themselves. Each test starts from a clean stored preference.
beforeEach(() => {
  window.localStorage.clear();
  setLanguagePreference('tr');
});

afterEach(() => cleanup());

// jsdom has no matchMedia. Tests run as "reduced motion" so exit animations end immediately.
if (!window.matchMedia) {
  window.matchMedia = (query: string) =>
    ({
      matches: query.includes('prefers-reduced-motion'),
      media: query,
      onchange: null,
      addEventListener: () => {},
      removeEventListener: () => {},
      addListener: () => {},
      removeListener: () => {},
      dispatchEvent: () => false,
    }) as MediaQueryList;
}

// jsdom has no canvas; axe-core probes it. Report "no 2D context" instead of logging noise.
HTMLCanvasElement.prototype.getContext = (() => null) as HTMLCanvasElement['getContext'];

// jsdom does no layout, so it has no scrollIntoView. Scrolling is checked on the running app.
Element.prototype.scrollIntoView ??= () => {};

import { describe, expect, it } from 'vitest';

import rawConfig from '../../src-tauri/tauri.conf.json';

interface TauriConfig {
  app: {
    withGlobalTauri?: boolean;
    security: { csp: string; devCsp: string; freezePrototype: boolean; capabilities: string[] };
    windows: Array<{
      label: string;
      width: number;
      height: number;
      minWidth: number;
      minHeight: number;
    }>;
  };
}

const config = rawConfig as unknown as TauriConfig;

const directives = new Map(
  config.app.security.csp
    .split(';')
    .map((part) => part.trim().split(/\s+/))
    .filter((tokens) => tokens[0])
    .map((tokens) => [tokens[0] as string, tokens.slice(1)]),
);

describe('production CSP', () => {
  it('has no dev server, eval or inline script', () => {
    expect(config.app.security.csp).not.toMatch(/localhost:1420|ws:|unsafe-eval|unsafe-inline/);
    expect(directives.get('script-src')).toEqual(["'self'"]);
    expect(directives.get('style-src')).toEqual(["'self'"]);
  });

  it('allows only local assets and Tauri IPC', () => {
    expect(directives.get('default-src')).toEqual(["'self'"]);
    expect(directives.get('font-src')).toEqual(["'self'"]);
    expect(directives.get('img-src')).toEqual(["'self'", 'data:']);
    // KL-014G: Vie's model is fetched from the app ('self'); GLTFLoader reads its embedded
    // textures through blob: URLs it creates itself. Voice lines play from the app ('self').
    expect(directives.get('connect-src')).toEqual([
      "'self'",
      'blob:',
      'ipc:',
      'http://ipc.localhost',
    ]);
    expect(directives.get('media-src')).toEqual(["'self'"]);
    expect(directives.get('object-src')).toEqual(["'none'"]);
    expect(directives.get('frame-ancestors')).toEqual(["'none'"]);
  });

  it('keeps Tauri globals off and the prototype frozen', () => {
    expect(config.app.withGlobalTauri).toBe(false);
    expect(config.app.security.freezePrototype).toBe(true);
    expect(config.app.security.capabilities).toEqual(['main', 'popup']);
  });

  it('opens a 1280×800 window with an 800×600 minimum', () => {
    const main = config.app.windows.find((window) => window.label === 'main');
    expect(main).toMatchObject({ width: 1280, height: 800, minWidth: 800, minHeight: 600 });
  });
});

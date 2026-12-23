// Bundles the extension into dist/. The Claude Agent SDK becomes a file of its own that is only
// loaded when a conversation is looked up, so a window that never needs it does not pay for it.
import { rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { build } from 'esbuild';

rmSync('dist', { recursive: true, force: true });
const common = {
  bundle: true,
  platform: 'node',
  format: 'cjs',
  target: 'node22',
  minify: true,
  legalComments: 'none',
  logLevel: 'warning',
};
await build({
  ...common,
  entryPoints: ['src/extension.ts'],
  outfile: 'dist/extension.js',
  external: ['vscode', './claudeSessions.js'],
});
await build({
  ...common,
  entryPoints: ['src/claudeSessions.ts'],
  outfile: 'dist/claudeSessions.js',
  // The SDK asks for its own place when it loads. CommonJS has no `import.meta`.
  define: { 'import.meta.url': 'importMetaUrl' },
  banner: { js: "const importMetaUrl = require('node:url').pathToFileURL(__filename).href;" },
});

// The tests run the sources. This makes sure the bundle loads as well, and answers.
const { sessionTitle } = createRequire(import.meta.url)('../dist/claudeSessions.js');
await sessionTitle('00000000-0000-4000-8000-000000000000');

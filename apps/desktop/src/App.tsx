import { BrandMark } from './components/ui';

/**
 * Production shell (PR-B). The Dashboard arrives with real runtime data in PR-C; until then the
 * window shows only the brand. No sample data is ever shown in production.
 */
export function App() {
  return (
    <main className="grid h-full place-items-center bg-background">
      <h1 className="sr-only">Klauvie</h1>
      <BrandMark />
    </main>
  );
}

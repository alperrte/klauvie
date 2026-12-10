import './styles/fonts';
import './styles/index.css';

import { StrictMode, Suspense, lazy } from 'react';
import { createRoot } from 'react-dom/client';

import { App } from './App';

// The component gallery exists only in development builds; production removes this branch.
const Gallery = import.meta.env.DEV ? lazy(() => import('./dev/Gallery')) : null;

function Root() {
  if (Gallery && window.location.hash !== '#shell') {
    return (
      <Suspense fallback={null}>
        <Gallery />
      </Suspense>
    );
  }
  return <App />;
}

const container = document.getElementById('root');
if (!container) throw new Error('Klauvie: #root element is missing from index.html');

createRoot(container).render(
  <StrictMode>
    <Root />
  </StrictMode>,
);

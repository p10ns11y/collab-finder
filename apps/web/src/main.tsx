import '@fontsource-variable/newsreader/opsz.css';
import '@fontsource/ibm-plex-sans/latin-400.css';
import '@fontsource/ibm-plex-sans/latin-500.css';
import '@fontsource/ibm-plex-sans/latin-600.css';
import { lazy, StrictMode, Suspense } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App.tsx';
import { ProofProvider } from './cards.tsx';
import { browserHost, watchUpdates } from './sw-update.ts';
import './index.css';

const ComparePage = lazy(() => import('./compare.tsx'));

const cleanPath = (path: string) => {
  const bare = path.replace(/\/+$/, '');
  return bare === '' ? '/' : bare;
};

function Root() {
  if (cleanPath(window.location.pathname) === '/compare') {
    return (
      <Suspense fallback={<p role="status" className="mx-auto max-w-[1440px] px-4 py-6 text-sm text-muted">Loading the comparison…</p>}>
        <ComparePage />
      </Suspense>
    );
  }
  return <ProofProvider><App /></ProofProvider>;
}

createRoot(document.getElementById('root')!).render(<StrictMode><Root /></StrictMode>);

if ('serviceWorker' in navigator && import.meta.env.PROD) {
  window.addEventListener('load', () => { void watchUpdates(browserHost()); });
}

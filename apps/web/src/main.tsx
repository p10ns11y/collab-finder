import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App.tsx';
import { ProofProvider } from './cards.tsx';
import { rememberWordsForReload } from './journey-store.ts';
import { browserHost, watchUpdates } from './sw-update.ts';
import './index.css';

window.addEventListener('pagehide', () => {
  const field = document.querySelector('[data-testid="free-text"]');
  if (field instanceof HTMLTextAreaElement) rememberWordsForReload(field.value);
});

function Root() {
  return <ProofProvider><App /></ProofProvider>;
}

createRoot(document.getElementById('root')!).render(<StrictMode><Root /></StrictMode>);

if ('serviceWorker' in navigator && import.meta.env.PROD) {
  void watchUpdates(browserHost());
}

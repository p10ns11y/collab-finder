import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App.tsx';
import { ProofProvider } from './cards.tsx';
import { browserHost, watchUpdates } from './sw-update.ts';
import './index.css';

function Root() {
  return <ProofProvider><App /></ProofProvider>;
}

createRoot(document.getElementById('root')!).render(<StrictMode><Root /></StrictMode>);

if ('serviceWorker' in navigator && import.meta.env.PROD) {
  window.addEventListener('load', () => { void watchUpdates(browserHost()); });
}

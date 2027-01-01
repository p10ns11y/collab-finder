export type UpdateHost = {
  sw: ServiceWorkerContainer;
  doc: Document;
  win: Window;
  store: Storage;
};

export const pageBuild = (doc: Document) => doc.querySelector('meta[name="kanithanj-build"]')?.getAttribute('content') ?? '';

export const watchUpdates = async (host: UpdateHost) => {
  let refreshing = false;
  let hadController = host.sw.controller !== null;

  const show = () => {
    if (host.doc.getElementById('sw-refresh')) return;
    const bar = host.doc.createElement('div');
    bar.id = 'sw-refresh';
    bar.className = 'sw-refresh';
    const text = host.doc.createElement('p');
    text.setAttribute('role', 'status');
    text.textContent = 'A new version is ready.';
    const button = host.doc.createElement('button');
    button.type = 'button';
    button.textContent = 'Reload';
    button.addEventListener('click', () => { void apply(); });
    bar.append(text, button);
    const place = () => {
      const slot = host.doc.querySelector('[data-sw-slot]');
      if (!slot) return false;
      slot.append(bar);
      return true;
    };
    if (place()) return;
    const watch = new MutationObserver(() => {
      if (place()) watch.disconnect();
    });
    watch.observe(host.doc.body, { childList: true, subtree: true });
  };

  const apply = async () => {
    if (refreshing) return;
    refreshing = true;
    const reg = await host.sw.getRegistration();
    const waiting = reg?.waiting;
    if (waiting) {
      await new Promise<void>((resolve) => {
        const done = () => {
          host.sw.removeEventListener('controllerchange', done);
          resolve();
        };
        host.sw.addEventListener('controllerchange', done);
        waiting.postMessage({ type: 'sw-skip' });
        host.win.setTimeout(done, 4000);
      });
    }
    host.win.location.reload();
  };

  const noteWaiting = () => {
    if (!hadController || refreshing) return;
    show();
  };

  host.sw.addEventListener('controllerchange', () => {
    if (!hadController) hadController = host.sw.controller !== null;
  });

  const reg = await host.sw.register('/sw.js');
  if (reg.waiting && host.sw.controller) noteWaiting();
  reg.addEventListener('updatefound', () => {
    const worker = reg.installing;
    worker?.addEventListener('statechange', () => {
      if ((worker.state === 'installed' || reg.waiting) && host.sw.controller) noteWaiting();
    });
  });
  return reg;
};

export const browserHost = (): UpdateHost => ({
  sw: navigator.serviceWorker,
  doc: document,
  win: window,
  store: sessionStorage,
});

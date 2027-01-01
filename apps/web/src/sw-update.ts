export type UpdateHost = {
  sw: ServiceWorkerContainer;
  doc: Document;
  win: Window;
  store: Storage;
};

const MARK = 'sw-refresh';

export const pageBuild = (doc: Document) => doc.querySelector('meta[name="kanithanj-build"]')?.getAttribute('content') ?? '';

export const hasUnsavedInput = (doc: Document) =>
  [...doc.querySelectorAll('input, textarea')].some((node) => {
    const field = node as HTMLInputElement | HTMLTextAreaElement;
    if ('type' in field && (field.type === 'hidden' || field.type === 'button' || field.type === 'submit' || field.type === 'checkbox' || field.type === 'radio')) return false;
    return field.value.trim() !== '';
  });

export const answerHello = (doc: Document) => ({ type: 'sw-hello' as const, build: pageBuild(doc), unsaved: hasUnsavedInput(doc) });

export const watchUpdates = async (host: UpdateHost) => {
  let interacted = false;
  let refreshing = host.store.getItem(MARK) === '1';
  if (refreshing) host.store.removeItem(MARK);
  let hadController = host.sw.controller !== null;
  const mark = () => { interacted = true; };
  host.win.addEventListener('pointerdown', mark);
  host.win.addEventListener('keydown', mark);
  host.win.addEventListener('input', mark);

  const reloadOnce = () => {
    if (refreshing) return;
    refreshing = true;
    host.store.setItem(MARK, '1');
    host.win.location.reload();
  };

  const show = () => {
    if (host.doc.getElementById('sw-refresh')) return;
    const bar = host.doc.createElement('div');
    bar.id = 'sw-refresh';
    bar.className = 'sw-refresh';
    const text = host.doc.createElement('p');
    text.setAttribute('role', 'status');
    text.setAttribute('aria-live', 'polite');
    text.textContent = 'New version available';
    const button = host.doc.createElement('button');
    button.type = 'button';
    button.textContent = 'Refresh';
    button.addEventListener('click', () => { reloadOnce(); });
    bar.append(text, button);
    host.doc.body.append(bar);
  };

  const askSkip = (worker: ServiceWorker | null | undefined) => {
    worker?.postMessage({ type: 'sw-skip' });
  };

  const onUpdate = () => {
    if (!hadController || refreshing) return;
    const worker = host.sw.controller;
    if (worker?.state === 'activating') {
      worker.addEventListener('statechange', () => { if (worker.state === 'activated') onUpdate(); });
      return;
    }
    if (!interacted) reloadOnce();
    else show();
  };

  host.sw.addEventListener('message', (event) => {
    const data = event.data as { type?: string } | undefined;
    if (data?.type === 'sw-hello') event.ports[0]?.postMessage(answerHello(host.doc));
    if (data?.type === 'sw-refresh') show();
  });

  host.sw.addEventListener('controllerchange', () => {
    if (!hadController) {
      hadController = host.sw.controller !== null;
      return;
    }
    onUpdate();
  });

  const reg = await host.sw.register('/sw.js');
  if (reg.waiting && host.sw.controller) askSkip(reg.waiting);
  reg.addEventListener('updatefound', () => {
    const worker = reg.installing;
    worker?.addEventListener('statechange', () => {
      if ((worker.state === 'installed' || reg.waiting) && host.sw.controller) askSkip(worker);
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

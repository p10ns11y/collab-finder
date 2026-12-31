import { useEffect, useId, useRef, type ReactNode } from 'react';
import { useNarrow } from '../../lib/media.ts';
import { cn } from '../../lib/utils.ts';
import { Button } from './button.tsx';

export function LayoutPopover({
  open, onOpenChange, title, trigger, children,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  trigger: ReactNode;
  children: ReactNode;
}) {
  const narrow = useNarrow();
  const titleId = useId();
  const panel = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return undefined;
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') onOpenChange(false); };
    window.addEventListener('keydown', onKey);
    panel.current?.querySelector<HTMLElement>('button, a, input, textarea, select')?.focus();
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onOpenChange]);
  return (
    <div className="relative inline-flex" data-slot="layout-popover" data-presentation={narrow ? 'sheet' : 'popover'}>
      {trigger}
      {open && (
        <>
          {narrow && <button type="button" aria-label="Close" className="fixed inset-0 z-40 bg-text/20" onClick={() => onOpenChange(false)} />}
          <div
            ref={panel}
            role="dialog"
            aria-modal="true"
            aria-labelledby={titleId}
            data-presentation={narrow ? 'sheet' : 'popover'}
            className={cn(
              'z-50 flex flex-col gap-3 border border-border bg-surface p-4 text-sm text-text shadow-md',
              narrow
                ? 'fixed inset-x-0 bottom-0 max-h-[80vh] w-full overflow-y-auto rounded-t-lg'
                : 'absolute right-0 top-full mt-2 w-[min(18rem,calc(100vw-2rem))] max-w-[calc(100vw-2rem)] rounded-lg',
            )}
          >
            {narrow && <div aria-hidden="true" className="mx-auto h-1 w-10 rounded-pill bg-border" />}
            <div className="flex items-start justify-between gap-2">
              <h2 id={titleId} className="text-base font-semibold">{title}</h2>
              <Button type="button" variant="ghost" size="sm" onClick={() => onOpenChange(false)}>Close</Button>
            </div>
            {children}
          </div>
        </>
      )}
    </div>
  );
}

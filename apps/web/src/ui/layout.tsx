import { useState, type ReactNode } from 'react';
import { useNarrow } from '../lib/media.ts';
import { cn } from '../lib/utils.ts';
import { Button } from '../components/ui/button.tsx';

export type SpaceToken = 1 | 2 | 3 | 4 | 6 | 8;
const GAP: Record<SpaceToken, string> = { 1: 'gap-1', 2: 'gap-2', 3: 'gap-3', 4: 'gap-4', 6: 'gap-6', 8: 'gap-8' };

export const Stack = (p: { gap?: SpaceToken; children: ReactNode; className?: string }) => (
  <div data-slot="stack" className={cn('flex min-w-0 flex-col', GAP[p.gap ?? 3], p.className)}>{p.children}</div>
);

export const Inline = (p: { gap?: SpaceToken; children: ReactNode; className?: string }) => (
  <div data-slot="inline" className={cn('flex min-w-0 flex-wrap items-center', GAP[p.gap ?? 2], p.className)}>{p.children}</div>
);

export function FilterBar(p: { activeCount: number; open?: boolean; onOpenChange?: (open: boolean) => void; children: ReactNode; className?: string }) {
  const narrow = useNarrow();
  const [local, setLocal] = useState(false);
  const open = p.open ?? local;
  const setOpen = p.onOpenChange ?? setLocal;
  if (!narrow) {
    return <div data-slot="filter-bar" data-state="inline" className={cn('flex min-w-0 flex-wrap items-center gap-2', p.className)}>{p.children}</div>;
  }
  return (
    <div data-slot="filter-bar" data-state="sheet" className={cn('min-w-0', p.className)}>
      <Button type="button" variant="outline" className="min-h-11 w-fit" aria-expanded={open} onClick={() => setOpen(!open)}>
        Filters, {p.activeCount}
      </Button>
      {open && <div className="flex min-w-0 flex-wrap items-center gap-2 pt-2">{p.children}</div>}
    </div>
  );
}

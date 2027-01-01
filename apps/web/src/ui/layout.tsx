import { type ReactNode } from 'react';
import { cn } from '../lib/utils.ts';

export type SpaceToken = 1 | 2 | 3 | 4 | 6 | 8;
const GAP: Record<SpaceToken, string> = { 1: 'gap-1', 2: 'gap-2', 3: 'gap-3', 4: 'gap-4', 6: 'gap-6', 8: 'gap-8' };

export const Stack = (p: { gap?: SpaceToken; children: ReactNode; className?: string }) => (
  <div data-slot="stack" className={cn('flex min-w-0 flex-col', GAP[p.gap ?? 3], p.className)}>{p.children}</div>
);

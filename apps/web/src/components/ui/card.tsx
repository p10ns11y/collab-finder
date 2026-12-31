import type { HTMLAttributes } from 'react';
import { cn } from '../../lib/utils.ts';

export function Card({ className, ...props }: HTMLAttributes<HTMLElement>) {
  return <article className={cn('rounded-lg border border-hairline bg-raised p-4 text-text shadow-[var(--shadow-raised)]', className)} {...props} />;
}

import { cva, type VariantProps } from 'class-variance-authority';
import type { HTMLAttributes } from 'react';
import { cn } from '../../lib/utils.ts';

const badgeVariants = cva('inline-flex items-center rounded-pill border px-2 py-0.5 text-xs font-medium', {
  variants: {
    tone: {
      neutral: 'border-hairline bg-surface text-muted',
      ok: 'border-success/35 bg-success-bg text-success',
      warn: 'border-flag/35 bg-flag-bg text-flag',
      stale: 'border-stale/35 bg-stale-bg text-stale',
      trap: 'border-flag bg-flag-bg text-flag',
    },
  },
  defaultVariants: { tone: 'neutral' },
});

export function Badge({ className, tone, ...props }: HTMLAttributes<HTMLSpanElement> & VariantProps<typeof badgeVariants>) {
  return <span className={cn(badgeVariants({ tone }), className)} {...props} />;
}

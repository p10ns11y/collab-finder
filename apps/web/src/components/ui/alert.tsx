import { cva, type VariantProps } from 'class-variance-authority';
import type { HTMLAttributes } from 'react';
import { cn } from '../../lib/utils.ts';

const alertVariants = cva('rounded-md border p-4 text-sm', {
  variants: {
    tone: {
      info: 'border-dashed border-border bg-raised text-muted',
      warn: 'border-flag/30 bg-flag-bg text-flag',
      stale: 'border-stale/25 bg-stale-bg text-stale',
      trap: 'border-flag bg-flag-bg text-flag',
      broken: 'border-flag bg-flag-bg text-flag',
    },
  },
  defaultVariants: { tone: 'info' },
});

export function Alert({ className, tone, ...props }: HTMLAttributes<HTMLDivElement> & VariantProps<typeof alertVariants>) {
  return <div className={cn(alertVariants({ tone }), className)} {...props} />;
}

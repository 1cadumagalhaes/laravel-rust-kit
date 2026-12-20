import type { HTMLAttributes } from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '@/lib/utils';

const alertVariants = cva('relative flex w-full gap-3 rounded-lg border p-4 text-sm text-foreground', {
  variants: {
    variant: {
      default: 'border-border bg-card',
      info: 'border-info/50 bg-info/10',
      success: 'border-success/50 bg-success/10',
      warning: 'border-warning/50 bg-warning/10',
      destructive: 'border-destructive/60 bg-destructive/10',
    },
  },
  defaultVariants: {
    variant: 'default',
  },
});

export type AlertProps = HTMLAttributes<HTMLDivElement> & VariantProps<typeof alertVariants>;

export function Alert({ variant = 'default', className, ...props }: AlertProps) {
  return <div className={cn(alertVariants({ variant }), className)} {...props} />;
}

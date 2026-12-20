import type { HTMLAttributes } from 'react';
import { cn } from '@/lib/utils';

export type AlertTitleProps = HTMLAttributes<HTMLParagraphElement>;

export function AlertTitle({ className, ...props }: AlertTitleProps) {
  return (
    <p
      className={cn('text-sm font-semibold leading-none tracking-tight text-foreground', className)}
      {...props}
    />
  );
}

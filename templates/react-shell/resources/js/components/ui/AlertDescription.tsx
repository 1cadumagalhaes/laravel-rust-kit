import type { HTMLAttributes } from 'react';
import { cn } from '@/lib/utils';

export type AlertDescriptionProps = HTMLAttributes<HTMLDivElement>;

export function AlertDescription({ className, ...props }: AlertDescriptionProps) {
  return (
    <div className={cn('text-sm leading-relaxed text-muted-foreground', className)} {...props} />
  );
}

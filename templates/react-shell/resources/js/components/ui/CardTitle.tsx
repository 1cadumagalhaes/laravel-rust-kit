import type { HTMLAttributes } from 'react';
import { cn } from '@/lib/utils';

export type CardTitleProps = HTMLAttributes<HTMLElement> & {
  as?: 'h2' | 'h3' | 'h4' | 'p';
};

export function CardTitle({ as: Comp = 'h2', className, ...props }: CardTitleProps) {
  return (
    <Comp className={cn('font-semibold leading-none tracking-tight', className)} {...props} />
  );
}

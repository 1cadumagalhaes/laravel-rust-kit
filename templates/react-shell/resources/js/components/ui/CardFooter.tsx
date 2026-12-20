import type { HTMLAttributes } from 'react';
import { cn } from '@/lib/utils';

export type CardFooterProps = HTMLAttributes<HTMLDivElement>;

export function CardFooter({ className, ...props }: CardFooterProps) {
  return <div className={cn('flex flex-wrap items-center gap-2 p-6 pt-0', className)} {...props} />;
}

import type { HTMLAttributes } from 'react';
import { cn } from '@/lib/utils';

export type CardHeaderProps = HTMLAttributes<HTMLDivElement>;

export function CardHeader({ className, ...props }: CardHeaderProps) {
  return <div className={cn('flex flex-col gap-1.5 p-6', className)} {...props} />;
}

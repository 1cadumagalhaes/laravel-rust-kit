import type { HTMLAttributes, ReactNode } from 'react';
import { cn } from '@/lib/utils';

export interface TableProps extends HTMLAttributes<HTMLDivElement> {
  caption?: string;
  tableClassName?: string;
  children?: ReactNode;
}

export function Table({ caption, className, tableClassName, children, ...props }: TableProps) {
  return (
    <div
      className={cn('relative w-full overflow-x-auto rounded-lg border border-border', className)}
      {...props}
    >
      <table
        className={cn(
          'w-full caption-bottom border-collapse text-sm [&_tbody_tr]:border-t [&_tbody_tr]:border-border [&_td]:px-4 [&_td]:py-3 [&_td]:align-middle [&_tfoot_tr]:border-t [&_tfoot_tr]:border-border [&_th]:px-4 [&_th]:py-3 [&_th]:text-start [&_th]:align-middle [&_th]:font-medium [&_th]:text-muted-foreground [&_thead_tr]:border-b [&_thead_tr]:border-border',
          tableClassName,
        )}
      >
        {caption ? (
          <caption className="px-4 py-3 text-start text-sm text-muted-foreground">{caption}</caption>
        ) : null}
        {children}
      </table>
    </div>
  );
}

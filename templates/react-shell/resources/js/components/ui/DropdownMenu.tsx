import { Fragment, type ReactNode } from 'react';
import * as DropdownMenuPrimitive from '@radix-ui/react-dropdown-menu';
import { cn } from '@/lib/utils';
import type { DropdownMenuAction } from './types';

export interface DropdownMenuProps {
  items?: DropdownMenuAction[];
  label?: string;
  side?: 'top' | 'right' | 'bottom' | 'left';
  align?: 'start' | 'center' | 'end';
  contentClassName?: string;
  trigger: ReactNode;
  header?: ReactNode;
  renderItem?: (item: DropdownMenuAction) => ReactNode;
  onSelect?: (id: string) => void;
  children?: ReactNode;
}

export function DropdownMenu({
  items = [],
  label,
  side = 'bottom',
  align = 'end',
  contentClassName,
  trigger,
  header,
  renderItem,
  onSelect,
  children,
}: DropdownMenuProps) {
  return (
    <DropdownMenuPrimitive.Root>
      <DropdownMenuPrimitive.Trigger asChild>{trigger}</DropdownMenuPrimitive.Trigger>
      <DropdownMenuPrimitive.Portal>
        <DropdownMenuPrimitive.Content
          side={side}
          align={align}
          sideOffset={6}
          collisionPadding={8}
          className={cn(
            'z-50 min-w-48 overflow-hidden rounded-lg border border-border bg-popover p-1 text-popover-foreground shadow-md',
            contentClassName,
          )}
        >
          {header}
          {label ? (
            <DropdownMenuPrimitive.Label className="px-2 py-1.5 text-xs font-semibold text-muted-foreground">
              {label}
            </DropdownMenuPrimitive.Label>
          ) : null}
          {items.map((item) => (
            <Fragment key={item.id}>
              {item.separatorBefore ? (
                <DropdownMenuPrimitive.Separator className="-mx-1 my-1 h-px bg-border" />
              ) : null}
              <DropdownMenuPrimitive.Item
                disabled={item.disabled}
                className={cn(
                  'flex min-h-10 cursor-pointer select-none items-center gap-2 rounded-sm px-2 py-1.5 text-sm outline-none data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground data-[disabled]:pointer-events-none data-[disabled]:opacity-50',
                  item.destructive &&
                    'text-destructive data-[highlighted]:bg-destructive/10 data-[highlighted]:text-destructive',
                )}
                onSelect={() => {
                  onSelect?.(item.id);
                }}
              >
                {renderItem ? (
                  renderItem(item)
                ) : (
                  <span className="flex min-w-0 flex-col">
                    <span className="truncate font-medium">{item.label}</span>
                    {item.description ? (
                      <span className="truncate text-xs text-muted-foreground">
                        {item.description}
                      </span>
                    ) : null}
                  </span>
                )}
              </DropdownMenuPrimitive.Item>
            </Fragment>
          ))}
          {children}
        </DropdownMenuPrimitive.Content>
      </DropdownMenuPrimitive.Portal>
    </DropdownMenuPrimitive.Root>
  );
}

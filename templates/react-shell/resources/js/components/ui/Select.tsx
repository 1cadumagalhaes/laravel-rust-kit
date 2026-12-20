import type { AriaAttributes } from 'react';
import { Check, ChevronDown } from 'lucide-react';
import * as SelectPrimitive from '@radix-ui/react-select';
import { cn } from '@/lib/utils';
import type { SelectOption } from './types';

/**
 * Radix Select throws when an item uses the empty string as its value, so the
 * shell maps `""` to a private sentinel at the Radix boundary and back again.
 */
const EMPTY_SELECT_VALUE = '__kit_select_empty__';

function toRadixValue(value: string): string {
  return value === '' ? EMPTY_SELECT_VALUE : value;
}

function fromRadixValue(value: string): string {
  return value === EMPTY_SELECT_VALUE ? '' : value;
}

export interface SelectProps {
  value?: string;
  onValueChange?: (value: string) => void;
  options: SelectOption[];
  placeholder?: string;
  id?: string;
  name?: string;
  disabled?: boolean;
  ariaLabel?: string;
  'aria-invalid'?: AriaAttributes['aria-invalid'];
  'aria-describedby'?: AriaAttributes['aria-describedby'];
  className?: string;
}

export function Select({
  value,
  onValueChange,
  options,
  placeholder,
  id,
  name,
  disabled = false,
  ariaLabel,
  'aria-invalid': ariaInvalid,
  'aria-describedby': ariaDescribedBy,
  className,
}: SelectProps) {
  return (
    <>
      {/*
        `name` is intentionally NOT forwarded to `SelectPrimitive.Root`: Radix
        then mounts its `BubbleSelect` (`<select aria-hidden="true">` with one
        `<option>` per item), which leaks every option label into the form DOM.
        The hidden input below keeps native form submission working without
        duplicating labels.
      */}
      <SelectPrimitive.Root
        value={value === undefined ? undefined : toRadixValue(value)}
        onValueChange={(next) => {
          onValueChange?.(fromRadixValue(next));
        }}
        disabled={disabled}
      >
        <SelectPrimitive.Trigger
          id={id}
          aria-label={ariaLabel}
          aria-invalid={ariaInvalid}
          aria-describedby={ariaDescribedBy}
          className={cn(
            'flex min-h-10 w-full items-center justify-between gap-2 rounded-md border border-input bg-background px-3 py-2 text-sm text-foreground shadow-sm transition-colors data-[placeholder]:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive',
            className,
          )}
        >
          <SelectPrimitive.Value placeholder={placeholder} />
          <SelectPrimitive.Icon className="flex size-4 shrink-0 items-center justify-center text-muted-foreground">
            <ChevronDown className="size-4" aria-hidden="true" />
          </SelectPrimitive.Icon>
        </SelectPrimitive.Trigger>
        <SelectPrimitive.Portal>
          <SelectPrimitive.Content
            position="popper"
            sideOffset={4}
            collisionPadding={8}
            className="z-50 min-w-[var(--radix-select-trigger-width)] overflow-hidden rounded-lg border border-border bg-popover text-popover-foreground shadow-md"
          >
            <SelectPrimitive.Viewport className="p-1">
              {options.map((option) => (
                <SelectPrimitive.Item
                  key={option.value}
                  value={toRadixValue(option.value)}
                  disabled={option.disabled}
                  className="relative flex min-h-10 w-full cursor-pointer select-none items-center rounded-sm py-1.5 ps-8 pe-2 text-sm outline-none data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground data-[disabled]:pointer-events-none data-[disabled]:opacity-50"
                >
                  <span className="absolute start-2 flex size-4 items-center justify-center">
                    <SelectPrimitive.ItemIndicator>
                      <Check className="size-4" aria-hidden="true" />
                    </SelectPrimitive.ItemIndicator>
                  </span>
                  <SelectPrimitive.ItemText>{option.label}</SelectPrimitive.ItemText>
                </SelectPrimitive.Item>
              ))}
            </SelectPrimitive.Viewport>
          </SelectPrimitive.Content>
        </SelectPrimitive.Portal>
      </SelectPrimitive.Root>
      {name ? (
        <input type="hidden" name={name} value={value ?? ''} disabled={disabled} />
      ) : null}
    </>
  );
}

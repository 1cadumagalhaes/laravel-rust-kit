import * as SwitchPrimitive from '@radix-ui/react-switch';
import { cn } from '@/lib/utils';

export interface SwitchProps {
  checked?: boolean;
  onCheckedChange?: (checked: boolean) => void;
  id?: string;
  name?: string;
  disabled?: boolean;
  ariaLabel?: string;
  className?: string;
}

export function Switch({
  checked,
  onCheckedChange,
  id,
  name,
  disabled = false,
  ariaLabel,
  className,
}: SwitchProps) {
  return (
    <SwitchPrimitive.Root
      id={id}
      name={name}
      checked={checked}
      onCheckedChange={onCheckedChange}
      disabled={disabled}
      aria-label={ariaLabel}
      className={cn(
        'group peer relative inline-flex min-h-10 w-14 shrink-0 cursor-pointer items-center justify-center rounded-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50',
        className,
      )}
    >
      <span
        aria-hidden="true"
        className="pointer-events-none absolute start-1 top-1/2 h-7 w-12 -translate-y-1/2 rounded-full border-2 border-transparent bg-muted-foreground transition-colors group-data-[state=checked]:bg-primary"
      />
      <SwitchPrimitive.Thumb className="pointer-events-none relative block size-6 rounded-full bg-background shadow-sm ring-0 transition-transform data-[state=checked]:translate-x-2 data-[state=unchecked]:-translate-x-2 rtl:data-[state=checked]:-translate-x-2 rtl:data-[state=unchecked]:translate-x-2" />
    </SwitchPrimitive.Root>
  );
}

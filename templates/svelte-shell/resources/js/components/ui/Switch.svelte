<script lang="ts">
  import { Switch } from 'bits-ui';
  import { cn } from '@/lib/utils';

  interface Props {
    checked?: boolean;
    onCheckedChange?: (checked: boolean) => void;
    id?: string;
    name?: string;
    disabled?: boolean;
    ariaLabel?: string;
    class?: string;
  }

  let {
    checked = $bindable(false),
    onCheckedChange = undefined,
    id = undefined,
    name = undefined,
    disabled = false,
    ariaLabel = undefined,
    class: className = undefined,
  }: Props = $props();
</script>

<Switch.Root
  bind:checked
  onCheckedChange={(next) => onCheckedChange?.(next)}
  {id}
  {name}
  {disabled}
  aria-label={ariaLabel}
  class={cn(
    'group peer relative inline-flex min-h-10 w-14 shrink-0 cursor-pointer items-center justify-center rounded-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50',
    className,
  )}
>
  <span
    aria-hidden="true"
    class="pointer-events-none absolute start-1 top-1/2 h-7 w-12 -translate-y-1/2 rounded-full border-2 border-transparent bg-muted-foreground transition-colors group-data-[state=checked]:bg-primary"
  ></span>
  <Switch.Thumb
    class="pointer-events-none relative block size-6 rounded-full bg-background shadow-sm ring-0 transition-transform data-[state=checked]:translate-x-2 data-[state=unchecked]:-translate-x-2 rtl:data-[state=checked]:-translate-x-2 rtl:data-[state=unchecked]:translate-x-2"
  />
</Switch.Root>

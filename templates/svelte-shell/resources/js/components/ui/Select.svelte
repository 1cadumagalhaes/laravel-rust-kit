<script lang="ts">
  import { Check, ChevronDown } from '@lucide/svelte';
  import { Select } from 'bits-ui';
  import { cn } from '@/lib/utils';
  import type { SelectOption } from './types';

  interface Props {
    value?: string;
    onValueChange?: (value: string) => void;
    options: SelectOption[];
    placeholder?: string;
    id?: string;
    name?: string;
    disabled?: boolean;
    ariaLabel?: string;
    'aria-invalid'?: boolean | 'true' | 'false';
    'aria-describedby'?: string;
    class?: string;
  }

  let {
    value = $bindable(''),
    onValueChange = undefined,
    options,
    placeholder = undefined,
    id = undefined,
    name = undefined,
    disabled = false,
    ariaLabel = undefined,
    'aria-invalid': ariaInvalid = undefined,
    'aria-describedby': ariaDescribedBy = undefined,
    class: className = undefined,
  }: Props = $props();
</script>

<!--
  `name` is intentionally NOT forwarded to `Select.Root`: bits-ui then mounts a
  hidden native `<select aria-hidden="true">` with one `<option>` per item,
  which leaks every option label into the form DOM. The hidden input below
  keeps native form submission working without duplicating labels.
-->
<Select.Root
  type="single"
  bind:value
  onValueChange={(next) => onValueChange?.(next)}
  {disabled}
  items={options}
>
  <Select.Trigger
    {id}
    aria-label={ariaLabel}
    aria-invalid={ariaInvalid}
    aria-describedby={ariaDescribedBy}
    class={cn(
      'flex min-h-10 w-full items-center justify-between gap-2 rounded-md border border-input bg-background px-3 py-2 text-sm text-foreground shadow-sm transition-colors data-[placeholder]:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive',
      className,
    )}
  >
    <Select.Value {placeholder} />
    <span class="flex size-4 shrink-0 items-center justify-center text-muted-foreground">
      <ChevronDown class="size-4" aria-hidden="true" />
    </span>
  </Select.Trigger>
  <Select.Portal>
    <Select.Content
      sideOffset={4}
      collisionPadding={8}
      class="z-50 min-w-[var(--bits-select-anchor-width)] overflow-hidden rounded-lg border border-border bg-popover text-popover-foreground shadow-md"
    >
      <Select.Viewport class="p-1">
        {#each options as option (option.value)}
          <Select.Item
            value={option.value}
            label={option.label}
            disabled={option.disabled}
            class="relative flex min-h-10 w-full cursor-pointer select-none items-center rounded-sm py-1.5 ps-8 pe-2 text-sm outline-none data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground data-[disabled]:pointer-events-none data-[disabled]:opacity-50"
          >
            <span class="absolute start-2 flex size-4 items-center justify-center">
              {#if option.value === value}
                <Check class="size-4" aria-hidden="true" />
              {/if}
            </span>
            {option.label}
          </Select.Item>
        {/each}
      </Select.Viewport>
    </Select.Content>
  </Select.Portal>
</Select.Root>
{#if name}
  <input type="hidden" {name} value={value ?? ''} {disabled} />
{/if}

<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  import { cn } from '@/lib/utils';

  interface Props extends Omit<HTMLInputAttributes, 'class' | 'value'> {
    value?: string | number | null;
    class?: string;
  }

  let { value = $bindable(''), class: className = undefined, ...rest }: Props = $props();
</script>

<input
  {...rest}
  bind:value
  class={cn(
    'flex min-h-10 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive md:text-sm',
    className,
  )}
/>

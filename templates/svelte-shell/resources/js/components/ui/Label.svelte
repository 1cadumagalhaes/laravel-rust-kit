<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';
  import { cn } from '@/lib/utils';

  interface Props extends Omit<HTMLAttributes<HTMLLabelElement>, 'class' | 'for'> {
    for?: string;
    class?: string;
    children?: Snippet;
  }

  let { for: htmlFor = undefined, class: className = undefined, children, ...rest }: Props = $props();
</script>

<label
  {...rest}
  for={htmlFor}
  class={cn(
    'text-sm font-medium leading-none text-foreground peer-disabled:cursor-not-allowed peer-disabled:opacity-70',
    className,
  )}
>
  {@render children?.()}
</label>

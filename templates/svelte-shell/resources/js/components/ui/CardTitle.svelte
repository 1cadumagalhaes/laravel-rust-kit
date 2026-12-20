<script lang="ts">
  import type { Snippet } from 'svelte';
  import { cn } from '@/lib/utils';

  interface Props {
    as?: 'h2' | 'h3' | 'h4' | 'p';
    class?: string;
    children?: Snippet;
  }

  let { as = 'h2', class: className = undefined, children }: Props = $props();
</script>

<svelte:element this={as} class={cn('font-semibold leading-none tracking-tight', className)}>
  {@render children?.()}
</svelte:element>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import { cn } from '@/lib/utils';

  interface Props {
    class?: string;
    children?: Snippet;
  }

  let { class: className = undefined, children }: Props = $props();
</script>

<p class={cn('text-sm font-semibold leading-none tracking-tight text-foreground', className)}>
  {@render children?.()}
</p>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import { cn } from '@/lib/utils';

  interface Props {
    class?: string;
    children?: Snippet;
  }

  let { class: className = undefined, children }: Props = $props();
</script>

<div class={cn('kit-card rounded-xl bg-card text-card-foreground', className)}>
  {@render children?.()}
</div>

<script lang="ts">
  import { Separator } from 'bits-ui';
  import { cn } from '@/lib/utils';

  interface Props {
    orientation?: 'horizontal' | 'vertical';
    decorative?: boolean;
    class?: string;
  }

  let {
    orientation = 'horizontal',
    decorative = true,
    class: className = undefined,
  }: Props = $props();
</script>

<Separator.Root
  {orientation}
  {decorative}
  class={cn(
    'shrink-0 bg-border',
    orientation === 'vertical' ? 'h-full w-px' : 'h-px w-full',
    className,
  )}
/>

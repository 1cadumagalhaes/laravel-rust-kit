<script lang="ts">
  import { cva, type VariantProps } from 'class-variance-authority';
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';
  import { cn } from '@/lib/utils';

  const alertVariants = cva('relative flex w-full gap-3 rounded-lg border p-4 text-sm text-foreground', {
    variants: {
      variant: {
        default: 'border-border bg-card',
        info: 'border-info/50 bg-info/10',
        success: 'border-success/50 bg-success/10',
        warning: 'border-warning/50 bg-warning/10',
        destructive: 'border-destructive/60 bg-destructive/10',
      },
    },
    defaultVariants: {
      variant: 'default',
    },
  });

  type AlertVariantProps = VariantProps<typeof alertVariants>;

  interface Props extends Omit<HTMLAttributes<HTMLDivElement>, 'class'> {
    variant?: AlertVariantProps['variant'];
    class?: string;
    children?: Snippet;
  }

  let { variant = 'default', class: className = undefined, children, ...rest }: Props = $props();
</script>

<div {...rest} class={cn(alertVariants({ variant }), className)}>
  {@render children?.()}
</div>

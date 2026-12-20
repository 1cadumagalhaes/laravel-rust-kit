<script lang="ts">
  import { cva, type VariantProps } from 'class-variance-authority';
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';
  import { cn } from '@/lib/utils';

  const badgeVariants = cva(
    'inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-xs font-semibold leading-none',
    {
      variants: {
        variant: {
          default: 'border-transparent bg-primary text-primary-foreground',
          secondary: 'border-transparent bg-secondary text-secondary-foreground',
          destructive: 'border-transparent bg-destructive text-destructive-foreground',
          outline: 'border-border text-foreground',
          success: 'border-transparent bg-success text-success-foreground',
          warning: 'border-transparent bg-warning text-warning-foreground',
          info: 'border-transparent bg-info text-info-foreground',
        },
      },
      defaultVariants: {
        variant: 'default',
      },
    },
  );

  type BadgeVariantProps = VariantProps<typeof badgeVariants>;

  interface Props extends Omit<HTMLAttributes<HTMLSpanElement>, 'class'> {
    variant?: BadgeVariantProps['variant'];
    class?: string;
    children?: Snippet;
  }

  let { variant = 'default', class: className = undefined, children, ...rest }: Props = $props();
</script>

<span {...rest} class={cn(badgeVariants({ variant }), className)}>
  {@render children?.()}
</span>

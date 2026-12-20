<script lang="ts">
  import { cva, type VariantProps } from 'class-variance-authority';
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import { cn } from '@/lib/utils';

  const buttonVariants = cva(
    'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50',
    {
      variants: {
        variant: {
          default: 'bg-primary text-primary-foreground hover:bg-primary/90',
          destructive: 'bg-destructive text-destructive-foreground hover:bg-destructive/90',
          outline:
            'border border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
          secondary: 'bg-secondary text-secondary-foreground hover:bg-secondary/80',
          ghost: 'text-foreground hover:bg-accent hover:text-accent-foreground',
          link: 'text-primary underline-offset-4 hover:underline',
        },
        size: {
          default: 'px-4 py-2',
          sm: 'px-3 py-1.5 text-sm',
          lg: 'min-h-11 px-6 py-2.5 text-base',
          icon: 'size-10 min-h-10 min-w-10 p-0',
        },
      },
      defaultVariants: {
        variant: 'default',
        size: 'default',
      },
    },
  );

  type ButtonVariantProps = VariantProps<typeof buttonVariants>;

  interface Props extends Omit<HTMLButtonAttributes, 'class' | 'type'> {
    variant?: ButtonVariantProps['variant'];
    size?: ButtonVariantProps['size'];
    type?: 'button' | 'submit' | 'reset';
    class?: string;
    children?: Snippet;
  }

  let {
    variant = 'default',
    size = 'default',
    type = 'button',
    class: className = undefined,
    children,
    ...rest
  }: Props = $props();
</script>

<button {...rest} {type} class={cn(buttonVariants({ variant, size }), className)}>
  {@render children?.()}
</button>

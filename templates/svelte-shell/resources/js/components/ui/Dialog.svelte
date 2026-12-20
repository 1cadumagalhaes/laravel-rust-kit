<script lang="ts">
  import { X } from '@lucide/svelte';
  import { Dialog } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { cn } from '@/lib/utils';

  interface Props {
    open?: boolean;
    title: string;
    description?: string;
    closeLabel?: string;
    class?: string;
    trigger?: Snippet<[{ props: Record<string, unknown> }]>;
    children?: Snippet;
    footer?: Snippet;
  }

  let {
    open = $bindable(false),
    title,
    description = '',
    closeLabel = undefined,
    class: className = undefined,
    trigger,
    children,
    footer,
  }: Props = $props();

  const i18n = useI18n();

  /** Falls back to the localized label so the close button is never unlabeled. */
  const resolvedCloseLabel = $derived(closeLabel ?? i18n.t('app.close'));
</script>

<Dialog.Root bind:open>
  {#if trigger}
    <Dialog.Trigger>
      {#snippet child({ props })}
        {@render trigger({ props })}
      {/snippet}
    </Dialog.Trigger>
  {/if}
  <Dialog.Portal>
    <Dialog.Overlay class="fixed inset-0 z-50 bg-overlay" />
    <Dialog.Content
      class={cn(
        'fixed left-1/2 top-1/2 z-50 grid max-h-[calc(100dvh-2rem)] w-[min(32rem,calc(100vw-2rem))] -translate-x-1/2 -translate-y-1/2 gap-4 overflow-y-auto rounded-xl border border-border bg-popover p-6 text-popover-foreground shadow-lg focus:outline-none',
        className,
      )}
    >
      <div class="flex items-start justify-between gap-4">
        <div class="grid gap-1.5">
          <Dialog.Title class="text-lg font-semibold leading-none tracking-tight">
            {title}
          </Dialog.Title>
          <Dialog.Description
            class={description === ''
              ? 'sr-only'
              : 'text-sm leading-relaxed text-muted-foreground'}
          >
            {description === '' ? title : description}
          </Dialog.Description>
        </div>
        <Dialog.Close
          class="-me-2 -mt-2 inline-flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          aria-label={resolvedCloseLabel}
        >
          <X class="size-4" aria-hidden="true" />
        </Dialog.Close>
      </div>

      {#if children}
        <div class="text-sm">
          {@render children()}
        </div>
      {/if}

      {#if footer}
        <div class="flex flex-wrap justify-end gap-2">
          {@render footer()}
        </div>
      {/if}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

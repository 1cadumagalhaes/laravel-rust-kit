<script lang="ts">
  import { CircleAlert, CircleCheck, Info, TriangleAlert, X } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import AlertTitle from '@/components/ui/AlertTitle.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { cn } from '@/lib/utils';
  import type { FlashLevel } from '@/types/generated';

  interface FlashAppearance {
    icon: LucideIcon;
    variant: 'info' | 'success' | 'warning' | 'destructive';
    labelKey: string;
    iconClass: string;
  }

  const APPEARANCE: Record<FlashLevel, FlashAppearance> = {
    info: { icon: Info, variant: 'info', labelKey: 'flash.info', iconClass: 'text-info' },
    success: {
      icon: CircleCheck,
      variant: 'success',
      labelKey: 'flash.success',
      iconClass: 'text-success',
    },
    warning: {
      icon: TriangleAlert,
      variant: 'warning',
      labelKey: 'flash.warning',
      iconClass: 'text-warning',
    },
    error: {
      icon: CircleAlert,
      variant: 'destructive',
      labelKey: 'flash.error',
      iconClass: 'text-destructive',
    },
  };

  interface Props {
    class?: string;
    onDismiss?: () => void;
  }

  let { class: className = undefined, onDismiss = undefined }: Props = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;

  let dismissedKey = $state<string | null>(null);

  const visible = $derived.by(() => {
    const message = shell.flash;
    if (!message) {
      return null;
    }
    const key = `${message.level}:${message.message}`;
    if (dismissedKey === key) {
      return null;
    }
    return { ...message, key, appearance: APPEARANCE[message.level] };
  });

  $effect(() => {
    if (shell.flash === null) {
      dismissedKey = null;
    }
  });

  function dismiss(): void {
    if (visible) {
      dismissedKey = visible.key;
    }
    onDismiss?.();
  }
</script>

{#if visible}
  {const appearance = $derived(visible.appearance)}
  {const Icon = $derived(appearance.icon)}
  <div
    role={visible.level === 'error' ? 'alert' : 'status'}
    aria-live={visible.level === 'error' ? 'assertive' : 'polite'}
  >
    <Alert variant={appearance.variant} class={cn('items-start', className)}>
      <Icon class={cn('mt-0.5 size-5 shrink-0', appearance.iconClass)} aria-hidden="true" />
      <div class="grid flex-1 gap-1">
        <AlertTitle>{t(appearance.labelKey)}</AlertTitle>
        <AlertDescription class="text-foreground/90">{visible.message}</AlertDescription>
      </div>
      <button
        type="button"
        class="-me-2 -mt-2 inline-flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        aria-label={t('app.dismiss')}
        onclick={dismiss}
      >
        <X class="size-4" aria-hidden="true" />
      </button>
    </Alert>
  </div>
{/if}

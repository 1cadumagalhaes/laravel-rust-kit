<script lang="ts">
  import { Link } from '@inertiajs/svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { openConsentBanner } from '@/lib/telemetry';
  import { cn } from '@/lib/utils';

  interface Props {
    class?: string;
  }

  let { class: className = undefined }: Props = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;

  const year = new Date().getFullYear();

  const footerItemClass =
    'inline-flex min-h-10 items-center rounded-md px-2 text-sm text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';
</script>

<footer
  class={cn('border-t border-border/70 bg-background/80 px-4 py-6 sm:px-6', className)}
>
  <div
    class="mx-auto flex w-full max-w-5xl flex-col items-center justify-between gap-3 sm:flex-row"
  >
    <p class="text-sm text-muted-foreground">
      {t('footer.copyright', { year, app: shell.props.appName })}
    </p>

    <nav
      aria-label={t('footer.navLabel')}
      class="flex flex-wrap items-center justify-center gap-x-1 gap-y-1 sm:justify-end"
    >
      <Link href="/terms" class={footerItemClass}>
        {t('footer.terms')}
      </Link>
      <Link href="/privacy" class={footerItemClass}>
        {t('footer.privacy')}
      </Link>
      <Link href="/contact" class={footerItemClass}>
        {t('footer.contact')}
      </Link>
      <Link href="/status" class={footerItemClass}>
        {t('footer.status')}
      </Link>
      <button
        type="button"
        class={footerItemClass}
        onclick={() => openConsentBanner()}
      >
        {t('footer.privacyPreferences')}
      </button>
    </nav>
  </div>
</footer>

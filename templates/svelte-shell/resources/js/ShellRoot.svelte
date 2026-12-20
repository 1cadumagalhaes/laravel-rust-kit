<script lang="ts">
  import { App, page } from '@inertiajs/svelte';
  import { BitsConfig } from 'bits-ui';
  import type { ComponentProps } from 'svelte';
  import { isRtlLocale } from '@/lib/i18n';

  type AppProps = ComponentProps<typeof App>;

  let {
    initialComponent,
    initialPage,
    resolveComponent,
    defaultLayout,
    serverRendered,
  }: AppProps = $props();

  interface LocaleCarrier {
    locale?: { locale?: string } | null;
  }

  /** Read the active locale tag from Inertia page props, tolerating missing props. */
  function localeTagFrom(value: unknown): string | undefined {
    if (typeof value !== 'object' || value === null) {
      return undefined;
    }
    const carrier = value as LocaleCarrier;
    const tag = carrier.locale?.locale;
    if (typeof tag === 'string' && tag.trim() !== '') {
      return tag;
    }
    return undefined;
  }

  const localeTag = $derived(
    localeTagFrom(page.props) ?? localeTagFrom(initialPage.props) ?? 'en',
  );
  const dir = $derived<'ltr' | 'rtl'>(isRtlLocale(localeTag) ? 'rtl' : 'ltr');

  $effect(() => {
    if (typeof document === 'undefined') {
      return;
    }
    document.documentElement.lang = localeTag;
    document.documentElement.dir = dir;
  });
</script>

<BitsConfig dir={dir} defaultLocale={localeTag}>
  <App
    {initialPage}
    {initialComponent}
    {resolveComponent}
    {defaultLayout}
    {serverRendered}
  />
</BitsConfig>

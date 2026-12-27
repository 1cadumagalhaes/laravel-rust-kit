import { createInertiaApp, router, usePage } from '@inertiajs/vue3';
import { ConfigProvider } from 'reka-ui';
import { computed, createApp, defineComponent, h, watchEffect, type DefineComponent } from 'vue';
import { initTheme } from '@/composables/useTheme';
import { isRtlLocale } from '@/lib/i18n';
import { trackPageView } from '@/lib/telemetry';
import '../css/app.css';

const pages = import.meta.glob<{ default: DefineComponent }>('./pages/**/*.vue');

async function resolvePage(name: string): Promise<DefineComponent> {
  const path = `./pages/${name}.vue`;
  const loader = pages[path];
  if (!loader) {
    throw new Error(`Inertia page not found: ${path}`);
  }
  const pageModule = await loader();
  return pageModule.default;
}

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

void createInertiaApp({
  resolve: (name) => resolvePage(name),
  setup({ el, App, props, plugin }) {
    if (!el) {
      return;
    }

    initTheme();

    router.on('navigate', () => {
      trackPageView();
    });

    const Root = defineComponent({
      name: 'ShellRoot',
      setup() {
        const page = usePage();

        const localeTag = computed(() => {
          const live: unknown = page.props;
          const initial: unknown = props.initialPage.props;
          return localeTagFrom(live) ?? localeTagFrom(initial) ?? 'en';
        });

        const dir = computed<'ltr' | 'rtl'>(() =>
          isRtlLocale(localeTag.value) ? 'rtl' : 'ltr',
        );

        watchEffect(() => {
          if (typeof document === 'undefined') {
            return;
          }
          document.documentElement.lang = localeTag.value;
          document.documentElement.dir = dir.value;
        });

        return () =>
          h(
            ConfigProvider,
            { dir: dir.value, locale: localeTag.value },
            { default: () => h(App, props) },
          );
      },
    });

    createApp(Root).use(plugin).mount(el);
  },
});

import { createInertiaApp, router } from '@inertiajs/react';
import { DirectionProvider } from '@radix-ui/react-direction';
import { useEffect, useState, type ComponentType } from 'react';
import { createRoot } from 'react-dom/client';
import { initTheme } from '@/hooks/useTheme';
import { isRtlLocale } from '@/lib/i18n';
import { trackPageView } from '@/lib/telemetry';
import '../css/app.css';

const pages = import.meta.glob<{ default: ComponentType<Record<string, unknown>> }>(
  './pages/**/*.tsx',
);

async function resolvePage(name: string): Promise<ComponentType<Record<string, unknown>>> {
  const path = `./pages/${name}.tsx`;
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
  setup({ el, App, props }) {
    if (!el) {
      return;
    }

    initTheme();

    const initialLocaleTag = localeTagFrom(props.initialPage.props) ?? 'en';

    function ShellRoot() {
      const [localeTag, setLocaleTag] = useState<string>(initialLocaleTag);

      useEffect(() => {
        const unsubscribe = router.on('navigate', (event) => {
          const next =
            localeTagFrom(event.detail.page.props) ??
            localeTagFrom(props.initialPage.props) ??
            'en';
          setLocaleTag(next);
          trackPageView();
        });
        return () => {
          unsubscribe();
        };
      }, []);

      const dir: 'ltr' | 'rtl' = isRtlLocale(localeTag) ? 'rtl' : 'ltr';

      useEffect(() => {
        document.documentElement.lang = localeTag;
        document.documentElement.dir = dir;
      }, [localeTag, dir]);

      return (
        <DirectionProvider dir={dir}>
          <App {...props} />
        </DirectionProvider>
      );
    }

    createRoot(el).render(<ShellRoot />);
  },
});

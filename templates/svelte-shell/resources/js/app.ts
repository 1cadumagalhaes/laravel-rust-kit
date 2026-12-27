import { createInertiaApp, router, type ResolvedComponent } from '@inertiajs/svelte';
import { mount, type Component } from 'svelte';
import ShellRoot from '@/ShellRoot.svelte';
import { trackPageView } from '@/lib/telemetry';
import { initTheme } from '@/lib/theme.svelte';
import '../css/app.css';

const pages = import.meta.glob<{ default: Component }>('./pages/**/*.svelte');

async function resolvePage(name: string): Promise<ResolvedComponent> {
  const path = `./pages/${name}.svelte`;
  const loader = pages[path];
  if (!loader) {
    throw new Error(`Inertia page not found: ${path}`);
  }
  const pageModule = await loader();
  return { default: pageModule.default };
}

void createInertiaApp({
  resolve: (name) => resolvePage(name),
  setup({ el, props }) {
    if (!el) {
      return;
    }

    initTheme();
    router.on('navigate', () => {
      trackPageView();
    });

    mount(ShellRoot, { target: el, props });
  },
});

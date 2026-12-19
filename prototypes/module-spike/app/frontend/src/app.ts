import { createApp, h, type DefineComponent } from 'vue';
import { createInertiaApp } from '@inertiajs/vue3';
import './styles/app.css';

const pages = import.meta.glob<{ default: DefineComponent }>('./Pages/**/*.vue');

createInertiaApp({
  resolve: async (name) => {
    const loader = pages[`./Pages/${name}.vue`];
    if (!loader) {
      throw new Error(`Inertia page not found: ./Pages/${name}.vue`);
    }
    const pageModule = await loader();
    return pageModule.default;
  },
  setup({ el, App, props, plugin }) {
    if (!el) {
      return;
    }
    createApp({ render: () => h(App, props) })
      .use(plugin)
      .mount(el);
  },
});

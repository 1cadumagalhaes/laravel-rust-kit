<script setup lang="ts">
import { computed } from 'vue';
import { Link, usePage } from '@inertiajs/vue3';
import type { SharedProps } from '../types/generated';

const page = usePage<SharedProps>();

const sortedNavigation = computed(() =>
  [...page.props.navigation].sort((left, right) => left.order - right.order),
);

const actorLabel = computed(() =>
  page.props.auth ? `Signed in as ${page.props.auth.name}` : 'Guest',
);

const installedModulesList = computed(() =>
  page.props.installedModules.length > 0 ? page.props.installedModules.join(', ') : 'none',
);

function normalizePath(rawUrl: string): string {
  const withoutQuery = rawUrl.split('?')[0] ?? '/';
  const trimmed = withoutQuery.replace(/\/+$/, '');
  return trimmed === '' ? '/' : trimmed;
}

function isActive(href: string): boolean {
  const current = normalizePath(page.url);
  const target = normalizePath(href);
  return current === target || (target !== '/' && current.startsWith(`${target}/`));
}
</script>

<template>
  <div class="app-shell">
    <a class="skip-link" href="#main-content">Skip to content</a>

    <header class="app-header">
      <div class="container app-header__inner">
        <p class="app-brand">{{ page.props.appName }}</p>
        <p class="app-actor">{{ actorLabel }}</p>
      </div>
    </header>

    <nav v-if="sortedNavigation.length > 0" class="app-nav" aria-label="Primary navigation">
      <div class="container">
        <ul class="app-nav__list">
          <li v-for="item in sortedNavigation" :key="item.id">
            <Link
              class="app-nav__link"
              :href="item.href"
              :aria-current="isActive(item.href) ? 'page' : undefined"
            >
              {{ item.label }}
            </Link>
          </li>
        </ul>
      </div>
    </nav>

    <main id="main-content" class="app-main" tabindex="-1">
      <div class="container">
        <slot />
      </div>
    </main>

    <footer class="app-footer">
      <div class="container">
        <span>Installed modules </span>
        <span class="app-footer__count">({{ page.props.installedModules.length }})</span>
        <span>: {{ installedModulesList }}</span>
      </div>
    </footer>
  </div>
</template>

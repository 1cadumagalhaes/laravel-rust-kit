<script setup lang="ts">
import AppSidebar from '@/components/shell/AppSidebar.vue';
import FlashBanner from '@/components/shell/FlashBanner.vue';
import { useI18n } from '@/composables/useI18n';

const { t } = useI18n();
</script>

<template>
  <div class="flex min-h-dvh flex-col bg-sidebar text-foreground md:flex-row">
    <a class="skip-link" href="#main-content">{{ t('app.skipToContent') }}</a>

    <AppSidebar />

    <div class="flex min-w-0 flex-1 flex-col md:p-2 md:ps-0">
      <div
        class="flex min-h-0 flex-1 flex-col bg-background md:rounded-xl md:border md:border-sidebar-border/80 md:shadow-2xs"
      >
        <FlashBanner class="mx-4 mt-4 sm:mx-6" />

        <main
          id="main-content"
          tabindex="-1"
          class="flex-1 px-4 py-6 focus-visible:outline-none sm:px-6 lg:px-8"
        >
          <div class="mx-auto w-full max-w-5xl">
            <slot />
          </div>
        </main>
      </div>
    </div>
  </div>
</template>

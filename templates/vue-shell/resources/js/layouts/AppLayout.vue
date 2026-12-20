<script setup lang="ts">
import AccountSwitcher from '@/components/shell/AccountSwitcher.vue';
import AppSidebar from '@/components/shell/AppSidebar.vue';
import FlashBanner from '@/components/shell/FlashBanner.vue';
import UserMenu from '@/components/shell/UserMenu.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';

const { showAccountSwitcher, user } = useShell();
const { t } = useI18n();
</script>

<template>
  <div class="flex min-h-dvh flex-col bg-background text-foreground md:flex-row">
    <a class="skip-link" href="#main-content">{{ t('app.skipToContent') }}</a>

    <AppSidebar />

    <div class="flex min-w-0 flex-1 flex-col">
      <header
        class="sticky top-0 z-20 flex min-h-16 items-center justify-end gap-2 border-b border-border bg-background/95 px-4 backdrop-blur sm:px-6"
      >
        <AccountSwitcher v-if="showAccountSwitcher" />
        <UserMenu v-if="user" />
      </header>

      <FlashBanner class="mx-4 mt-4 sm:mx-6" />

      <main
        id="main-content"
        tabindex="-1"
        class="flex-1 px-4 py-6 focus-visible:outline-none sm:px-6 lg:px-8"
      >
        <div class="mx-auto w-full max-w-6xl">
          <slot />
        </div>
      </main>
    </div>
  </div>
</template>

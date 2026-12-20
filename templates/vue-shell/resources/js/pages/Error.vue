<script setup lang="ts">
import { computed } from 'vue';
import { Link } from '@inertiajs/vue3';
import { CircleAlert, Home } from 'lucide-vue-next';
import AuthLayout from '@/layouts/AuthLayout.vue';
import Card from '@/components/ui/Card.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardFooter from '@/components/ui/CardFooter.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import { useI18n } from '@/composables/useI18n';
import type { ErrorPageProps } from '@/types/pages';

const props = defineProps<ErrorPageProps>();

const { t } = useI18n();

const contextualMessage = computed(() => {
  if (props.status === 403) {
    return t('error.forbidden');
  }
  if (props.status === 404) {
    return t('error.notFound');
  }
  const message = props.message.trim();
  return message === '' ? t('error.title') : message;
});
</script>

<template>
  <AuthLayout>
    <Card>
      <CardHeader class="items-center gap-3 text-center">
        <span
          class="flex size-12 items-center justify-center rounded-full bg-destructive/10 text-destructive"
          aria-hidden="true"
        >
          <CircleAlert class="size-6" aria-hidden="true" />
        </span>
        <p class="text-5xl font-semibold leading-none tracking-tight tabular-nums text-foreground">
          {{ props.status }}
        </p>
        <div class="grid gap-1.5">
          <h1 class="text-xl font-semibold leading-none tracking-tight text-foreground">
            {{ t('error.status', { status: props.status }) }}
          </h1>
          <CardDescription>{{ contextualMessage }}</CardDescription>
        </div>
      </CardHeader>
      <CardFooter class="justify-center">
        <Link
          href="/"
          class="inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <Home class="size-4" aria-hidden="true" />
          {{ t('error.goHome') }}
        </Link>
      </CardFooter>
    </Card>
  </AuthLayout>
</template>

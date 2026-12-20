<script setup lang="ts">
import { computed, ref, watch, type Component } from 'vue';
import { CircleAlert, CircleCheck, Info, TriangleAlert, X } from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { cn } from '@/lib/utils';
import type { FlashLevel } from '@/types/generated';

interface FlashAppearance {
  icon: Component;
  variant: 'info' | 'success' | 'warning' | 'destructive';
  labelKey: string;
  iconClass: string;
}

const APPEARANCE: Record<FlashLevel, FlashAppearance> = {
  info: { icon: Info, variant: 'info', labelKey: 'flash.info', iconClass: 'text-info' },
  success: {
    icon: CircleCheck,
    variant: 'success',
    labelKey: 'flash.success',
    iconClass: 'text-success',
  },
  warning: {
    icon: TriangleAlert,
    variant: 'warning',
    labelKey: 'flash.warning',
    iconClass: 'text-warning',
  },
  error: { icon: CircleAlert, variant: 'destructive', labelKey: 'flash.error', iconClass: 'text-destructive' },
};

const props = withDefaults(
  defineProps<{
    class?: string;
  }>(),
  { class: undefined },
);

const emit = defineEmits<{
  (event: 'dismiss'): void;
}>();

const { flash } = useShell();
const { t } = useI18n();

const dismissedKey = ref<string | null>(null);

const visible = computed(() => {
  const message = flash.value;
  if (!message) {
    return null;
  }
  const key = `${message.level}:${message.message}`;
  if (dismissedKey.value === key) {
    return null;
  }
  return { ...message, key, appearance: APPEARANCE[message.level] };
});

watch(flash, () => {
  const message = flash.value;
  if (!message) {
    dismissedKey.value = null;
  }
});

function dismiss(): void {
  if (visible.value) {
    dismissedKey.value = visible.value.key;
  }
  emit('dismiss');
}
</script>

<template>
  <div
    v-if="visible"
    :role="visible.level === 'error' ? 'alert' : 'status'"
    :aria-live="visible.level === 'error' ? 'assertive' : 'polite'"
  >
    <Alert :variant="visible.appearance.variant" :class="cn('items-start', props.class)">
      <component
        :is="visible.appearance.icon"
        :class="cn('mt-0.5 size-5 shrink-0', visible.appearance.iconClass)"
        aria-hidden="true"
      />
      <div class="grid flex-1 gap-1">
        <AlertTitle>{{ t(visible.appearance.labelKey) }}</AlertTitle>
        <AlertDescription class="text-foreground/90">{{ visible.message }}</AlertDescription>
      </div>
      <button
        type="button"
        class="-me-2 -mt-2 inline-flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        :aria-label="t('app.dismiss')"
        @click="dismiss"
      >
        <X class="size-4" aria-hidden="true" />
      </button>
    </Alert>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue';
import { X } from 'lucide-vue-next';
import {
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
  DialogTrigger,
} from 'reka-ui';
import { cn } from '@/lib/utils';
import { useI18n } from '@/composables/useI18n';

const open = defineModel<boolean>('open', { default: false });

const props = withDefaults(
  defineProps<{
    title: string;
    description?: string;
    closeLabel?: string;
    class?: string;
  }>(),
  {
    description: '',
    closeLabel: undefined,
    class: undefined,
  },
);

const { t } = useI18n();
const resolvedCloseLabel = computed(() => props.closeLabel ?? t('app.close'));

defineSlots<{
  trigger?: () => unknown;
  default?: () => unknown;
  footer?: () => unknown;
}>();
</script>

<template>
  <DialogRoot v-model:open="open">
    <DialogTrigger v-if="$slots.trigger" as-child>
      <slot name="trigger" />
    </DialogTrigger>
    <DialogPortal>
      <DialogOverlay class="fixed inset-0 z-50 bg-overlay" />
      <DialogContent
        :class="
          cn(
            'fixed left-1/2 top-1/2 z-50 grid max-h-[calc(100dvh-2rem)] w-[min(32rem,calc(100vw-2rem))] -translate-x-1/2 -translate-y-1/2 gap-4 overflow-y-auto rounded-xl border border-border bg-popover p-6 text-popover-foreground shadow-lg focus:outline-none',
            props.class,
          )
        "
      >
        <div class="flex items-start justify-between gap-4">
          <div class="grid gap-1.5">
            <DialogTitle class="text-lg font-semibold leading-none tracking-tight">
              {{ props.title }}
            </DialogTitle>
            <DialogDescription
              :class="
                props.description === ''
                  ? 'sr-only'
                  : 'text-sm leading-relaxed text-muted-foreground'
              "
            >
              {{ props.description === '' ? props.title : props.description }}
            </DialogDescription>
          </div>
          <DialogClose
            class="-me-2 -mt-2 inline-flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            :aria-label="resolvedCloseLabel"
          >
            <X class="size-4" aria-hidden="true" />
          </DialogClose>
        </div>

        <div v-if="$slots.default" class="text-sm">
          <slot />
        </div>

        <div v-if="$slots.footer" class="flex flex-wrap justify-end gap-2">
          <slot name="footer" />
        </div>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>

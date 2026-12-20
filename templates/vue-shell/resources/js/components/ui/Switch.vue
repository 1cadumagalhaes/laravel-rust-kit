<script setup lang="ts">
import { SwitchRoot, SwitchThumb } from 'reka-ui';
import { cn } from '@/lib/utils';

const model = defineModel<boolean>({ default: false });

const props = withDefaults(
  defineProps<{
    id?: string;
    name?: string;
    disabled?: boolean;
    ariaLabel?: string;
    class?: string;
  }>(),
  {
    id: undefined,
    name: undefined,
    disabled: false,
    ariaLabel: undefined,
    class: undefined,
  },
);

function onUpdate(value: unknown): void {
  if (typeof value === 'boolean') {
    model.value = value;
  }
}
</script>

<template>
  <SwitchRoot
    :id="props.id"
    :name="props.name"
    :model-value="model"
    :disabled="props.disabled"
    :aria-label="props.ariaLabel"
    :class="
      cn(
        'group peer relative inline-flex min-h-10 w-14 shrink-0 cursor-pointer items-center justify-center rounded-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50',
        props.class,
      )
    "
    @update:model-value="onUpdate"
  >
    <span
      aria-hidden="true"
      class="pointer-events-none absolute start-1 top-1/2 h-7 w-12 -translate-y-1/2 rounded-full border-2 border-transparent bg-muted-foreground transition-colors group-data-[state=checked]:bg-primary"
    />
    <SwitchThumb
      class="pointer-events-none relative block size-6 rounded-full bg-background shadow-sm ring-0 transition-transform data-[state=checked]:translate-x-2 data-[state=unchecked]:-translate-x-2 rtl:data-[state=checked]:-translate-x-2 rtl:data-[state=unchecked]:translate-x-2"
    />
  </SwitchRoot>
</template>

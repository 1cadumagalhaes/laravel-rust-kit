<script setup lang="ts">
import { Label, type LabelProps } from 'reka-ui';
import { cn } from '@/lib/utils';

const props = withDefaults(
  defineProps<{
    for?: string;
    class?: string;
    as?: LabelProps['as'];
    asChild?: boolean;
  }>(),
  {
    for: undefined,
    class: undefined,
    as: undefined,
    asChild: false,
  },
);
</script>

<template>
  <Label
    :for="props.for"
    :as="props.as"
    :as-child="props.asChild"
    :class="
      cn(
        'text-sm font-medium leading-none text-foreground peer-disabled:cursor-not-allowed peer-disabled:opacity-70',
        props.class,
      )
    "
  >
    <slot />
  </Label>
</template>

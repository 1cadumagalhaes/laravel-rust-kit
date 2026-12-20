<script setup lang="ts">
import { cn } from '@/lib/utils';

const props = withDefaults(
  defineProps<{
    as?: 'h2' | 'h3' | 'h4' | 'p';
    class?: string;
  }>(),
  { as: 'h2', class: undefined },
);
</script>

<template>
  <component :is="props.as" :class="cn('font-semibold leading-none tracking-tight', props.class)">
    <slot />
  </component>
</template>

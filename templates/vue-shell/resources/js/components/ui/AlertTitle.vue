<script setup lang="ts">
import { cn } from '@/lib/utils';

const props = withDefaults(
  defineProps<{
    class?: string;
  }>(),
  { class: undefined },
);
</script>

<template>
  <p :class="cn('text-sm font-semibold leading-none tracking-tight text-foreground', props.class)">
    <slot />
  </p>
</template>

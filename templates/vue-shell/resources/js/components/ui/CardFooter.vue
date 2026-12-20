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
  <div :class="cn('flex flex-wrap items-center gap-2 p-6 pt-0', props.class)">
    <slot />
  </div>
</template>

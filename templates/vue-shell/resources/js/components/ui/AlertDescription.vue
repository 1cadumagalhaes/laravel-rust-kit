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
  <div :class="cn('text-sm leading-relaxed text-muted-foreground', props.class)">
    <slot />
  </div>
</template>

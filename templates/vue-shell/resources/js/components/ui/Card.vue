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
  <div
    :class="cn('rounded-xl border border-border bg-card text-card-foreground shadow-sm', props.class)"
  >
    <slot />
  </div>
</template>

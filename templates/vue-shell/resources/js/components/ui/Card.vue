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
    :class="cn('kit-card rounded-xl bg-card text-card-foreground', props.class)"
  >
    <slot />
  </div>
</template>

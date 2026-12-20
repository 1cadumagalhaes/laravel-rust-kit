<script setup lang="ts">
import MagicLink from './MagicLink.vue';
import type { MagicLinkPageProps } from '@/types/auth';

const props = defineProps<MagicLinkPageProps>();
</script>

<template>
  <MagicLink v-bind="props" />
</template>

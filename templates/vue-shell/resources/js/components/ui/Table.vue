<script setup lang="ts">
import { cn } from '@/lib/utils';

const props = withDefaults(
  defineProps<{
    caption?: string;
    class?: string;
    tableClass?: string;
  }>(),
  {
    caption: undefined,
    class: undefined,
    tableClass: undefined,
  },
);
</script>

<template>
  <div :class="cn('relative w-full overflow-x-auto rounded-lg border border-border', props.class)">
    <table
      :class="
        cn(
          'w-full caption-bottom border-collapse text-sm [&_tbody_tr]:border-t [&_tbody_tr]:border-border [&_td]:px-4 [&_td]:py-3 [&_td]:align-middle [&_tfoot_tr]:border-t [&_tfoot_tr]:border-border [&_th]:px-4 [&_th]:py-3 [&_th]:text-start [&_th]:align-middle [&_th]:font-medium [&_th]:text-muted-foreground [&_thead_tr]:border-b [&_thead_tr]:border-border',
          props.tableClass,
        )
      "
    >
      <caption v-if="props.caption" class="px-4 py-3 text-start text-sm text-muted-foreground">
        {{ props.caption }}
      </caption>
      <slot />
    </table>
  </div>
</template>

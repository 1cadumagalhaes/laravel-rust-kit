<script setup lang="ts">
import { TabsContent, TabsList, TabsRoot, TabsTrigger } from 'reka-ui';
import { cn } from '@/lib/utils';
import type { TabItem } from './types';

const model = defineModel<string>();

const props = withDefaults(
  defineProps<{
    tabs: TabItem[];
    class?: string;
  }>(),
  { class: undefined },
);

function onUpdate(value: string | number): void {
  if (typeof value === 'string') {
    model.value = value;
  }
}
</script>

<template>
  <TabsRoot
    :model-value="model"
    :class="cn('flex flex-col gap-4', props.class)"
    @update:model-value="onUpdate"
  >
    <TabsList
      class="inline-flex w-fit flex-wrap items-center gap-1 rounded-lg bg-muted p-1 text-muted-foreground"
    >
      <TabsTrigger
        v-for="tab in props.tabs"
        :key="tab.value"
        :value="tab.value"
        :disabled="tab.disabled"
        class="inline-flex min-h-10 items-center justify-center whitespace-nowrap rounded-md px-3 py-2 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50 data-[state=active]:bg-background data-[state=active]:text-foreground data-[state=active]:shadow-sm"
      >
        {{ tab.label }}
      </TabsTrigger>
    </TabsList>
    <TabsContent
      v-for="tab in props.tabs"
      :key="tab.value"
      :value="tab.value"
      class="focus-visible:outline-none"
    >
      <slot :name="`tab-${tab.value}`" :value="tab.value" />
    </TabsContent>
  </TabsRoot>
</template>

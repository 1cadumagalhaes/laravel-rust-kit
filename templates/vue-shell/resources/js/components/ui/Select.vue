<script setup lang="ts">
import { Check, ChevronDown } from 'lucide-vue-next';
import {
  SelectContent,
  SelectIcon,
  SelectItem,
  SelectItemIndicator,
  SelectItemText,
  SelectPortal,
  SelectRoot,
  SelectTrigger,
  SelectValue,
  SelectViewport,
} from 'reka-ui';
import { cn } from '@/lib/utils';
import type { SelectOption } from './types';

const model = defineModel<string>();

const props = withDefaults(
  defineProps<{
    options: SelectOption[];
    placeholder?: string;
    id?: string;
    name?: string;
    disabled?: boolean;
    ariaLabel?: string;
    class?: string;
  }>(),
  {
    placeholder: undefined,
    id: undefined,
    name: undefined,
    disabled: false,
    ariaLabel: undefined,
    class: undefined,
  },
);

function onValueChange(value: unknown): void {
  if (typeof value === 'string') {
    model.value = value;
  }
}
</script>

<template>
  <SelectRoot
    :model-value="model"
    :name="props.name"
    :disabled="props.disabled"
    @update:model-value="onValueChange"
  >
    <SelectTrigger
      :id="props.id"
      :aria-label="props.ariaLabel"
      :class="
        cn(
          'flex min-h-10 w-full items-center justify-between gap-2 rounded-md border border-input bg-background px-3 py-2 text-sm text-foreground shadow-sm transition-colors data-[placeholder]:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50',
          props.class,
        )
      "
    >
      <SelectValue :placeholder="props.placeholder" />
      <SelectIcon class="flex size-4 shrink-0 items-center justify-center text-muted-foreground">
        <ChevronDown class="size-4" aria-hidden="true" />
      </SelectIcon>
    </SelectTrigger>
    <SelectPortal>
      <SelectContent
        position="popper"
        :side-offset="4"
        :collision-padding="8"
        class="z-50 min-w-[var(--reka-select-trigger-width)] overflow-hidden rounded-lg border border-border bg-popover text-popover-foreground shadow-md"
      >
        <SelectViewport class="p-1">
          <SelectItem
            v-for="option in props.options"
            :key="option.value"
            :value="option.value"
            :disabled="option.disabled"
            class="relative flex min-h-10 w-full cursor-pointer select-none items-center rounded-sm py-1.5 ps-8 pe-2 text-sm outline-none data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground data-[disabled]:pointer-events-none data-[disabled]:opacity-50"
          >
            <span class="absolute start-2 flex size-4 items-center justify-center">
              <SelectItemIndicator>
                <Check class="size-4" aria-hidden="true" />
              </SelectItemIndicator>
            </span>
            <SelectItemText>{{ option.label }}</SelectItemText>
          </SelectItem>
        </SelectViewport>
      </SelectContent>
    </SelectPortal>
  </SelectRoot>
</template>

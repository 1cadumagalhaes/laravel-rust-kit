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
    /** Mirrors `aria-invalid` on the trigger for accessible validation wiring. */
    ariaInvalid?: string;
    /** Mirrors `aria-describedby` on the trigger so hints and errors are announced. */
    ariaDescribedby?: string;
    class?: string;
  }>(),
  {
    placeholder: undefined,
    id: undefined,
    name: undefined,
    disabled: false,
    ariaLabel: undefined,
    ariaInvalid: undefined,
    ariaDescribedby: undefined,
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
  <!--
    `name` is intentionally NOT forwarded to `SelectRoot`: reka-ui then mounts
    its `BubbleSelect` (`<select aria-hidden="true">` with one `<option>` per
    item), which leaks every option label into the form DOM. The hidden input
    below keeps native form submission working without duplicating labels.
  -->
  <SelectRoot :model-value="model" :disabled="props.disabled" @update:model-value="onValueChange">
    <SelectTrigger
      :id="props.id"
      :aria-label="props.ariaLabel"
      :aria-invalid="props.ariaInvalid"
      :aria-describedby="props.ariaDescribedby"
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
  <input
    v-if="props.name"
    type="hidden"
    :name="props.name"
    :value="model ?? ''"
    :disabled="props.disabled"
  />
</template>

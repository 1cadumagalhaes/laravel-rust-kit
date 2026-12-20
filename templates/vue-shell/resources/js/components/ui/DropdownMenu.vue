<script setup lang="ts">
import {
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuPortal,
  DropdownMenuRoot,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from 'reka-ui';
import { cn } from '@/lib/utils';
import type { DropdownMenuAction } from './types';

const props = withDefaults(
  defineProps<{
    items?: DropdownMenuAction[];
    label?: string;
    side?: 'top' | 'right' | 'bottom' | 'left';
    align?: 'start' | 'center' | 'end';
    contentClass?: string;
  }>(),
  {
    items: () => [],
    label: undefined,
    side: 'bottom',
    align: 'end',
    contentClass: undefined,
  },
);

const emit = defineEmits<{
  (event: 'select', id: string): void;
}>();

defineSlots<{
  trigger?: () => unknown;
  header?: () => unknown;
  item?: (slotProps: { item: DropdownMenuAction }) => unknown;
  default?: () => unknown;
}>();

function onSelect(id: string): void {
  emit('select', id);
}
</script>

<template>
  <DropdownMenuRoot>
    <DropdownMenuTrigger as-child>
      <slot name="trigger" />
    </DropdownMenuTrigger>
    <DropdownMenuPortal>
      <DropdownMenuContent
        :side="props.side"
        :align="props.align"
        :side-offset="6"
        :collision-padding="8"
        :class="
          cn(
            'z-50 min-w-48 overflow-hidden rounded-lg border border-border bg-popover p-1 text-popover-foreground shadow-md',
            props.contentClass,
          )
        "
      >
        <slot name="header" />
        <DropdownMenuLabel
          v-if="props.label"
          class="px-2 py-1.5 text-xs font-semibold text-muted-foreground"
        >
          {{ props.label }}
        </DropdownMenuLabel>
        <template v-for="item in props.items" :key="item.id">
          <DropdownMenuSeparator
            v-if="item.separatorBefore"
            class="-mx-1 my-1 h-px bg-border"
          />
          <DropdownMenuItem
            :disabled="item.disabled"
            :class="
              cn(
                'flex min-h-10 cursor-pointer select-none items-center gap-2 rounded-sm px-2 py-1.5 text-sm outline-none data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground data-[disabled]:pointer-events-none data-[disabled]:opacity-50',
                item.destructive &&
                  'text-destructive data-[highlighted]:bg-destructive/10 data-[highlighted]:text-destructive',
              )
            "
            @select="onSelect(item.id)"
          >
            <slot name="item" :item="item">
              <span class="flex min-w-0 flex-col">
                <span class="truncate font-medium">{{ item.label }}</span>
                <span
                  v-if="item.description"
                  class="truncate text-xs text-muted-foreground"
                >
                  {{ item.description }}
                </span>
              </span>
            </slot>
          </DropdownMenuItem>
        </template>
        <slot />
      </DropdownMenuContent>
    </DropdownMenuPortal>
  </DropdownMenuRoot>
</template>

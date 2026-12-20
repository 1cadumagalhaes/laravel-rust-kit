<script lang="ts">
  import { DropdownMenu } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import { cn } from '@/lib/utils';
  import type { DropdownMenuAction } from './types';

  interface Props {
    items?: DropdownMenuAction[];
    label?: string;
    side?: 'top' | 'right' | 'bottom' | 'left';
    align?: 'start' | 'center' | 'end';
    contentClass?: string;
    onSelect?: (id: string) => void;
    trigger?: Snippet<[{ props: Record<string, unknown> }]>;
    header?: Snippet;
    item?: Snippet<[DropdownMenuAction]>;
    children?: Snippet;
  }

  let {
    items = [],
    label = undefined,
    side = 'bottom',
    align = 'end',
    contentClass = undefined,
    onSelect = undefined,
    trigger,
    header,
    item: itemSnippet,
    children,
  }: Props = $props();

  function handleSelect(id: string): void {
    onSelect?.(id);
  }
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger>
    {#snippet child({ props })}
      {@render trigger?.({ props })}
    {/snippet}
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content
      {side}
      {align}
      sideOffset={6}
      collisionPadding={8}
      aria-label={label}
      class={cn(
        'z-50 min-w-48 overflow-hidden rounded-lg border border-border bg-popover p-1 text-popover-foreground shadow-md',
        contentClass,
      )}
    >
      {@render header?.()}
      {#if label}
        <div class="px-2 py-1.5 text-xs font-semibold text-muted-foreground">
          {label}
        </div>
      {/if}
      {#each items as action (action.id)}
        {#if action.separatorBefore}
          <DropdownMenu.Separator class="-mx-1 my-1 h-px bg-border" />
        {/if}
        <DropdownMenu.Item
          disabled={action.disabled}
          class={cn(
            'flex min-h-10 cursor-pointer select-none items-center gap-2 rounded-sm px-2 py-1.5 text-sm outline-none data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground data-[disabled]:pointer-events-none data-[disabled]:opacity-50',
            action.destructive &&
              'text-destructive data-[highlighted]:bg-destructive/10 data-[highlighted]:text-destructive',
          )}
          onSelect={() => handleSelect(action.id)}
        >
          {#if itemSnippet}
            {@render itemSnippet(action)}
          {:else}
            <span class="flex min-w-0 flex-col">
              <span class="truncate font-medium">{action.label}</span>
              {#if action.description}
                <span class="truncate text-xs text-muted-foreground">
                  {action.description}
                </span>
              {/if}
            </span>
          {/if}
        </DropdownMenu.Item>
      {/each}
      {@render children?.()}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>

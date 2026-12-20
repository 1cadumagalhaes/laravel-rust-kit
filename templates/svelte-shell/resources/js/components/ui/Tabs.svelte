<script lang="ts">
  import { Tabs } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import { cn } from '@/lib/utils';
  import type { TabItem } from './types';

  interface Props {
    value?: string;
    onValueChange?: (value: string) => void;
    tabs: TabItem[];
    class?: string;
    panel?: Snippet<[string]>;
  }

  let {
    value = $bindable(''),
    onValueChange = undefined,
    tabs,
    class: className = undefined,
    panel,
  }: Props = $props();
</script>

<Tabs.Root
  bind:value
  onValueChange={(next) => onValueChange?.(next)}
  class={cn('flex flex-col gap-4', className)}
>
  <Tabs.List
    class="inline-flex w-fit flex-wrap items-center gap-1 rounded-lg bg-muted p-1 text-muted-foreground"
  >
    {#each tabs as tab (tab.value)}
      <Tabs.Trigger
        value={tab.value}
        disabled={tab.disabled}
        class="inline-flex min-h-10 items-center justify-center whitespace-nowrap rounded-md px-3 py-2 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50 data-[state=active]:bg-background data-[state=active]:text-foreground data-[state=active]:shadow-sm"
      >
        {tab.label}
      </Tabs.Trigger>
    {/each}
  </Tabs.List>
  {#each tabs as tab (tab.value)}
    <Tabs.Content value={tab.value} class="focus-visible:outline-none">
      {#if panel}
        {@render panel(tab.value)}
      {/if}
    </Tabs.Content>
  {/each}
</Tabs.Root>

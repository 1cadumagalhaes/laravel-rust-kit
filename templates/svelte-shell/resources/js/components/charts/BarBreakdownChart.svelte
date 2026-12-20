<script lang="ts" module>
  export interface BarBreakdownItem {
    label: string;
    value: number;
    meta?: string;
  }
</script>

<script lang="ts">
  interface Props {
    data: BarBreakdownItem[];
    ariaLabel: string;
    formatValue?: (value: number) => string;
    emptyLabel?: string;
  }

  let { data, ariaLabel, formatValue = undefined, emptyLabel = undefined }: Props = $props();

  let activeIndex = $state<number | null>(null);

  const maxValue = $derived.by(() => {
    let max = 0;
    for (const item of data) {
      if (Number.isFinite(item.value) && item.value > max) {
        max = item.value;
      }
    }
    return max > 0 ? max : 1;
  });

  function formatVal(value: number): string {
    if (formatValue) {
      return formatValue(value);
    }
    return new Intl.NumberFormat().format(value);
  }

  function barWidthPct(value: number): number {
    const safe = Number.isFinite(value) ? Math.max(0, value) : 0;
    return Math.min(100, Math.max(0, (safe / maxValue) * 100));
  }

  function itemAriaLabel(item: BarBreakdownItem): string {
    const meta = item.meta ? ` (${item.meta})` : '';
    return `${item.label}: ${formatVal(item.value)}${meta}`;
  }

  function setActive(index: number | null): void {
    activeIndex = index;
  }
</script>

{#if data.length === 0}
  <div
    class="flex min-h-48 items-center justify-center rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground"
  >
    {emptyLabel ?? '—'}
  </div>
{:else}
  <div role="region" aria-label={ariaLabel} class="grid gap-3">
    {#each data as item, index (item.label + '-' + index)}
      <!--
        Each row is a roving-focus target that highlights the matching bar and
        names its value, so a noninteractive tabindex is intentional here.
      -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        tabindex="0"
        role="group"
        aria-label={itemAriaLabel(item)}
        class={[
          'grid gap-1.5 rounded-lg border border-transparent px-2 py-1.5 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
          activeIndex === index ? 'border-border bg-muted/50' : 'hover:bg-muted/30',
        ]}
        onmouseenter={() => setActive(index)}
        onmouseleave={() => setActive(null)}
        onfocus={() => setActive(index)}
        onblur={() => setActive(null)}
      >
        <div class="flex flex-wrap items-baseline justify-between gap-2 text-sm">
          <span class="min-w-0 truncate font-medium text-foreground">{item.label}</span>
          <span class="flex shrink-0 items-baseline gap-2 tabular-nums">
            <span class="font-semibold text-foreground">{formatVal(item.value)}</span>
            {#if item.meta}
              <span class="text-xs text-muted-foreground">{item.meta}</span>
            {/if}
          </span>
        </div>

        <svg
          viewBox="0 0 100 8"
          preserveAspectRatio="none"
          role="img"
          aria-label={itemAriaLabel(item)}
          class="h-2.5 w-full overflow-hidden rounded-full"
        >
          <rect x="0" y="0" width="100" height="8" rx="4" fill="var(--muted)" />
          <rect
            x="0"
            y="0"
            width={barWidthPct(item.value)}
            height="8"
            rx="4"
            fill="var(--primary)"
            class="transition-[width] duration-300 ease-out"
          />
        </svg>
      </div>
    {/each}
  </div>
{/if}

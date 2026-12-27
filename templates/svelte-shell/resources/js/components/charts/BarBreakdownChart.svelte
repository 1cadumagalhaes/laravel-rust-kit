<script lang="ts" module>
  export interface BarBreakdownItem {
    label: string;
    value: number;
    meta?: string;
  }
</script>

<script lang="ts">
  import type { RankedBarItem } from '@/types/charts';
  import RankedBarChart from './RankedBarChart.svelte';

  interface Props {
    data: BarBreakdownItem[];
    ariaLabel: string;
    formatValue?: (value: number) => string;
    emptyLabel?: string;
  }

  let {
    data,
    ariaLabel,
    formatValue = undefined,
    emptyLabel = undefined,
  }: Props = $props();

  const rankedItems: RankedBarItem[] = $derived(
    data.map((item, index) => ({
      id: `${item.label}-${index}`,
      label: item.label,
      value: item.value,
      meta: item.meta,
    })),
  );
</script>

<RankedBarChart
  items={rankedItems}
  {ariaLabel}
  {formatValue}
  {emptyLabel}
  maxRows={Math.max(8, rankedItems.length)}
/>

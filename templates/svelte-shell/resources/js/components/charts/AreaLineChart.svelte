<script lang="ts" module>
  export interface AreaLinePoint {
    label: string;
    value: number;
    secondary?: number;
  }
</script>

<script lang="ts">
  import type { TimeSeriesPoint } from '@/types/charts';
  import TimeSeriesChart from './TimeSeriesChart.svelte';

  interface Props {
    data: AreaLinePoint[];
    ariaLabel: string;
    formatValue?: (value: number) => string;
    emptyLabel?: string;
    valueLabel?: string;
    secondaryLabel?: string;
  }

  let {
    data,
    ariaLabel,
    formatValue = undefined,
    emptyLabel = undefined,
    valueLabel = undefined,
    secondaryLabel = undefined,
  }: Props = $props();

  const seriesData: TimeSeriesPoint[] = $derived(
    data.map((point) => ({
      label: point.label,
      value: point.value,
    })),
  );

  const secondaryValues: (number | undefined)[] | undefined = $derived.by(() => {
    const hasAny = data.some(
      (point) =>
        typeof point.secondary === 'number' && Number.isFinite(point.secondary),
    );
    if (!hasAny) {
      return undefined;
    }
    return data.map((point) => point.secondary);
  });
</script>

<TimeSeriesChart
  data={seriesData}
  {ariaLabel}
  seriesLabel={valueLabel}
  {formatValue}
  {emptyLabel}
  {secondaryValues}
  {secondaryLabel}
/>

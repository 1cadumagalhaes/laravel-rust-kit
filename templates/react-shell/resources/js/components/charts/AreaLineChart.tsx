/**
 * Thin area-line wrapper over `TimeSeriesChart` for the pre-v1.2 call sites
 * that pass a `{ label, value, secondary }` series instead of chart points.
 */
import { useMemo } from 'react';
import type { TimeSeriesPoint } from '@/types/charts';
import TimeSeriesChart from './TimeSeriesChart';

export interface AreaLinePoint {
  label: string;
  value: number;
  secondary?: number;
}

export interface AreaLineChartProps {
  data: AreaLinePoint[];
  ariaLabel: string;
  formatValue?: (value: number) => string;
  emptyLabel?: string;
  valueLabel?: string;
  secondaryLabel?: string;
}

export function AreaLineChart({
  data,
  ariaLabel,
  formatValue,
  emptyLabel,
  valueLabel,
  secondaryLabel,
}: AreaLineChartProps) {
  const seriesData = useMemo<TimeSeriesPoint[]>(
    () => data.map((point) => ({ label: point.label, value: point.value })),
    [data],
  );

  const secondaryValues = useMemo<(number | undefined)[] | undefined>(() => {
    const hasAny = data.some(
      (point) =>
        typeof point.secondary === 'number' && Number.isFinite(point.secondary),
    );
    if (!hasAny) {
      return undefined;
    }
    return data.map((point) => point.secondary);
  }, [data]);

  return (
    <TimeSeriesChart
      data={seriesData}
      ariaLabel={ariaLabel}
      seriesLabel={valueLabel}
      formatValue={formatValue}
      emptyLabel={emptyLabel}
      secondaryValues={secondaryValues}
      secondaryLabel={secondaryLabel}
    />
  );
}

export default AreaLineChart;

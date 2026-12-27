/**
 * Thin ranked-bar wrapper for pre-v1.2 call sites that pass a simple
 * `{ label, value, meta }` breakdown instead of ranked chart items.
 */
import { useMemo } from 'react';
import type { RankedBarItem } from '@/types/charts';
import RankedBarChart from './RankedBarChart';

export interface BarBreakdownItem {
  label: string;
  value: number;
  meta?: string;
}

export interface BarBreakdownChartProps {
  data: BarBreakdownItem[];
  ariaLabel: string;
  formatValue?: (value: number) => string;
  emptyLabel?: string;
}

export function BarBreakdownChart({
  data,
  ariaLabel,
  formatValue,
  emptyLabel,
}: BarBreakdownChartProps) {
  const rankedItems = useMemo<RankedBarItem[]>(
    () =>
      data.map((item, index) => ({
        id: `${item.label}-${index}`,
        label: item.label,
        value: item.value,
        meta: item.meta,
      })),
    [data],
  );

  return (
    <RankedBarChart
      items={rankedItems}
      ariaLabel={ariaLabel}
      formatValue={formatValue}
      emptyLabel={emptyLabel}
      maxRows={Math.max(8, rankedItems.length)}
    />
  );
}

export default BarBreakdownChart;

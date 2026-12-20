import { useMemo, useState } from 'react';
import { cn } from '@/lib/utils';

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
  const [activeIndex, setActiveIndex] = useState<number | null>(null);

  const maxValue = useMemo(() => {
    let max = 0;
    for (const item of data) {
      if (Number.isFinite(item.value) && item.value > max) {
        max = item.value;
      }
    }
    return max > 0 ? max : 1;
  }, [data]);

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

  if (data.length === 0) {
    return (
      <div className="flex min-h-48 items-center justify-center rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground">
        {emptyLabel ?? '—'}
      </div>
    );
  }

  return (
    <div role="region" aria-label={ariaLabel} className="grid gap-3">
      {data.map((item, index) => {
        const formatted = formatVal(item.value);
        return (
          <div
            key={`${item.label}-${index}`}
            tabIndex={0}
            className={cn(
              'grid gap-1.5 rounded-lg border border-transparent px-2 py-1.5 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
              activeIndex === index ? 'border-border bg-muted/50' : 'hover:bg-muted/30',
            )}
            onMouseEnter={() => setActiveIndex(index)}
            onMouseLeave={() => setActiveIndex(null)}
            onFocus={() => setActiveIndex(index)}
            onBlur={() => setActiveIndex(null)}
          >
            <div className="flex flex-wrap items-baseline justify-between gap-2 text-sm">
              <span className="min-w-0 truncate font-medium text-foreground">{item.label}</span>
              <span className="flex shrink-0 items-baseline gap-2 tabular-nums">
                <span className="font-semibold text-foreground">{formatted}</span>
                {item.meta ? (
                  <span className="text-xs text-muted-foreground">{item.meta}</span>
                ) : null}
              </span>
            </div>

            <svg
              viewBox="0 0 100 8"
              preserveAspectRatio="none"
              role="img"
              aria-label={`${item.label}: ${formatted}${item.meta ? ` (${item.meta})` : ''}`}
              className="h-2.5 w-full overflow-hidden rounded-full"
            >
              <rect x={0} y={0} width={100} height={8} rx={4} fill="var(--muted)" />
              <rect
                x={0}
                y={0}
                width={barWidthPct(item.value)}
                height={8}
                rx={4}
                fill="var(--primary)"
                className="transition-[width] duration-300 ease-out"
              />
            </svg>
          </div>
        );
      })}
    </div>
  );
}

export default BarBreakdownChart;

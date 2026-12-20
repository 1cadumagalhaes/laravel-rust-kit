import {
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type PointerEvent,
} from 'react';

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

const SVG_WIDTH = 640;
const SVG_HEIGHT = 240;
const PAD_LEFT = 64;
const PAD_RIGHT = 18;
const PAD_TOP = 20;
const PAD_BOTTOM = 36;
const PLOT_WIDTH = SVG_WIDTH - PAD_LEFT - PAD_RIGHT;
const PLOT_HEIGHT = SVG_HEIGHT - PAD_TOP - PAD_BOTTOM;

function formatAxisTick(value: number, formatValue?: (value: number) => string): string {
  if (formatValue) {
    const formatted = formatValue(Math.round(value));
    if (formatted.length <= 12) {
      return formatted;
    }
  }
  const abs = Math.abs(value);
  if (abs >= 1_000_000) {
    return `${(value / 1_000_000).toFixed(1)}M`;
  }
  if (abs >= 1_000) {
    return `${(value / 1_000).toFixed(1)}k`;
  }
  return String(Math.round(value));
}

export function AreaLineChart({
  data,
  ariaLabel,
  formatValue,
  emptyLabel,
  valueLabel,
  secondaryLabel,
}: AreaLineChartProps) {
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [activeIndex, setActiveIndex] = useState<number | null>(null);

  const hasSecondary = useMemo(
    () =>
      data.some(
        (point) => typeof point.secondary === 'number' && Number.isFinite(point.secondary),
      ),
    [data],
  );

  const maxPrimary = useMemo(() => {
    let max = 0;
    for (const point of data) {
      if (Number.isFinite(point.value) && point.value > max) {
        max = point.value;
      }
    }
    return max > 0 ? max * 1.12 : 1;
  }, [data]);

  const maxSecondary = useMemo(() => {
    let max = 0;
    for (const point of data) {
      if (
        typeof point.secondary === 'number' &&
        Number.isFinite(point.secondary) &&
        point.secondary > max
      ) {
        max = point.secondary;
      }
    }
    return max > 0 ? max * 1.15 : 1;
  }, [data]);

  function formatVal(value: number): string {
    if (formatValue) {
      return formatValue(value);
    }
    return new Intl.NumberFormat().format(value);
  }

  function xFor(index: number): number {
    const count = data.length;
    if (count <= 1) {
      return PAD_LEFT + PLOT_WIDTH / 2;
    }
    return PAD_LEFT + (index / (count - 1)) * PLOT_WIDTH;
  }

  const plottedPoints = useMemo(() => {
    const count = data.length;
    return data.map((point, index) => {
      const x =
        count <= 1
          ? PAD_LEFT + PLOT_WIDTH / 2
          : PAD_LEFT + (index / (count - 1)) * PLOT_WIDTH;
      const safePrimary = Number.isFinite(point.value) ? Math.max(0, point.value) : 0;
      const y = PAD_TOP + PLOT_HEIGHT - (safePrimary / maxPrimary) * PLOT_HEIGHT;
      const ySecondary =
        typeof point.secondary === 'number' && Number.isFinite(point.secondary)
          ? PAD_TOP +
            PLOT_HEIGHT -
            (Math.max(0, point.secondary) / maxSecondary) * PLOT_HEIGHT
          : null;

      return {
        ...point,
        index,
        x,
        y,
        ySecondary,
      };
    });
  }, [data, maxPrimary, maxSecondary]);

  const linePath = useMemo(() => {
    if (plottedPoints.length === 0) {
      return '';
    }
    return plottedPoints
      .map((pt, idx) => `${idx === 0 ? 'M' : 'L'} ${pt.x.toFixed(2)} ${pt.y.toFixed(2)}`)
      .join(' ');
  }, [plottedPoints]);

  const areaPath = useMemo(() => {
    if (plottedPoints.length === 0) {
      return '';
    }
    const baseY = (PAD_TOP + PLOT_HEIGHT).toFixed(2);
    if (plottedPoints.length === 1) {
      const only = plottedPoints[0]!;
      return `M ${(only.x - 16).toFixed(2)} ${baseY} L ${(only.x - 16).toFixed(2)} ${only.y.toFixed(2)} L ${(only.x + 16).toFixed(2)} ${only.y.toFixed(2)} L ${(only.x + 16).toFixed(2)} ${baseY} Z`;
    }
    const first = plottedPoints[0]!;
    const last = plottedPoints[plottedPoints.length - 1]!;
    return `${linePath} L ${last.x.toFixed(2)} ${baseY} L ${first.x.toFixed(2)} ${baseY} Z`;
  }, [plottedPoints, linePath]);

  const secondaryPath = useMemo(() => {
    const pts = plottedPoints.filter((pt) => pt.ySecondary !== null);
    if (pts.length < 2) {
      return '';
    }
    return pts
      .map(
        (pt, idx) =>
          `${idx === 0 ? 'M' : 'L'} ${pt.x.toFixed(2)} ${(pt.ySecondary as number).toFixed(2)}`,
      )
      .join(' ');
  }, [plottedPoints]);

  const yTicks = useMemo(() => {
    const steps = 3;
    return Array.from({ length: steps + 1 }, (_, step) => {
      const ratio = step / steps;
      const value = maxPrimary * (1 - ratio);
      const y = PAD_TOP + ratio * PLOT_HEIGHT;
      return { value, y, label: formatAxisTick(value, formatValue) };
    });
  }, [maxPrimary, formatValue]);

  const xTickIndices = useMemo<number[]>(() => {
    const count = data.length;
    if (count === 0) {
      return [];
    }
    if (count <= 6) {
      return data.map((_, i) => i);
    }
    const maxTicks = 5;
    const indices = new Set<number>([0, count - 1]);
    for (let i = 1; i < maxTicks; i += 1) {
      indices.add(Math.round((i / maxTicks) * (count - 1)));
    }
    return [...indices].sort((a, b) => a - b);
  }, [data]);

  const activePoint =
    activeIndex !== null ? (plottedPoints[activeIndex] ?? null) : null;

  /** Text announced by the polite live region during keyboard navigation. */
  const activeAnnouncement = useMemo(() => {
    if (!activePoint) {
      return '';
    }
    const formattedPrimary = formatValue
      ? formatValue(activePoint.value)
      : new Intl.NumberFormat().format(activePoint.value);
    const parts = [`${activePoint.label}: ${formattedPrimary}`];
    if (typeof activePoint.secondary === 'number' && Number.isFinite(activePoint.secondary)) {
      const formatted = new Intl.NumberFormat().format(activePoint.secondary);
      parts.push(`${secondaryLabel ?? ''} ${formatted}`.trim());
    }
    return parts.join(', ');
  }, [activePoint, formatValue, secondaryLabel]);

  const tooltipStyle = useMemo<CSSProperties>(() => {
    if (!activePoint) {
      return {};
    }
    const leftPct = (activePoint.x / SVG_WIDTH) * 100;
    const topPct = (activePoint.y / SVG_HEIGHT) * 100;
    const clampedLeft = Math.min(82, Math.max(18, leftPct));
    return {
      left: `${clampedLeft.toFixed(2)}%`,
      top: `${Math.max(6, topPct - 8).toFixed(2)}%`,
      transform: 'translate(-50%, -100%)',
    };
  }, [activePoint]);

  function updateIndexFromClientX(clientX: number): void {
    const el = svgRef.current;
    if (!el || plottedPoints.length === 0) {
      return;
    }
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) {
      return;
    }
    const svgX = ((clientX - rect.left) / rect.width) * SVG_WIDTH;
    let nearest = 0;
    let bestDist = Infinity;
    for (const pt of plottedPoints) {
      const dist = Math.abs(pt.x - svgX);
      if (dist < bestDist) {
        bestDist = dist;
        nearest = pt.index;
      }
    }
    setActiveIndex(nearest);
  }

  function handlePointerMove(event: PointerEvent<SVGSVGElement>): void {
    updateIndexFromClientX(event.clientX);
  }

  function handlePointerLeave(): void {
    setActiveIndex(null);
  }

  function handleFocus(): void {
    if (data.length > 0 && activeIndex === null) {
      setActiveIndex(data.length - 1);
    }
  }

  function handleBlur(): void {
    setActiveIndex(null);
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    const count = data.length;
    if (count === 0) {
      return;
    }
    if (event.key === 'ArrowRight') {
      event.preventDefault();
      setActiveIndex((current) =>
        current === null ? 0 : Math.min(count - 1, current + 1),
      );
    } else if (event.key === 'ArrowLeft') {
      event.preventDefault();
      setActiveIndex((current) =>
        current === null ? count - 1 : Math.max(0, current - 1),
      );
    } else if (event.key === 'Home') {
      event.preventDefault();
      setActiveIndex(0);
    } else if (event.key === 'End') {
      event.preventDefault();
      setActiveIndex(count - 1);
    } else if (event.key === 'Escape') {
      setActiveIndex(null);
    }
  }

  if (data.length === 0) {
    return (
      <div className="flex min-h-48 items-center justify-center rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground">
        {emptyLabel ?? '—'}
      </div>
    );
  }

  return (
    <div className="grid gap-3">
      <div
        className="relative rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        tabIndex={0}
        role="group"
        aria-label={ariaLabel}
        onFocus={handleFocus}
        onBlur={handleBlur}
        onKeyDown={handleKeyDown}
      >
        <svg
          ref={svgRef}
          viewBox={`0 0 ${SVG_WIDTH} ${SVG_HEIGHT}`}
          role="img"
          aria-label={ariaLabel}
          className="h-auto w-full touch-pan-y select-none overflow-visible"
          onPointerMove={handlePointerMove}
          onPointerLeave={handlePointerLeave}
        >
          <g aria-hidden="true">
            {yTicks.map((tick) => (
              <g key={tick.y}>
                <line
                  x1={PAD_LEFT}
                  y1={tick.y}
                  x2={SVG_WIDTH - PAD_RIGHT}
                  y2={tick.y}
                  stroke="var(--border)"
                  strokeWidth={1}
                  strokeDasharray="4 4"
                />
                <text
                  x={PAD_LEFT - 10}
                  y={tick.y + 4}
                  textAnchor="end"
                  fill="var(--muted-foreground)"
                  fontSize={11}
                  style={{ fontVariantNumeric: 'tabular-nums' }}
                >
                  {tick.label}
                </text>
              </g>
            ))}

            <line
              x1={PAD_LEFT}
              y1={PAD_TOP + PLOT_HEIGHT}
              x2={SVG_WIDTH - PAD_RIGHT}
              y2={PAD_TOP + PLOT_HEIGHT}
              stroke="var(--border)"
              strokeWidth={1}
            />

            <path
              d={areaPath}
              style={{ fill: 'color-mix(in srgb, var(--primary) 18%, transparent)' }}
            />

            {secondaryPath ? (
              <path
                d={secondaryPath}
                fill="none"
                stroke="var(--muted-foreground)"
                strokeWidth={1.5}
                strokeDasharray="4 4"
                strokeOpacity={0.7}
                strokeLinejoin="round"
                strokeLinecap="round"
              />
            ) : null}

            <path
              d={linePath}
              fill="none"
              stroke="var(--primary)"
              strokeWidth={2.25}
              strokeLinejoin="round"
              strokeLinecap="round"
            />

            {plottedPoints.map((pt) => (
              <circle
                key={`dot-${pt.index}`}
                cx={pt.x}
                cy={pt.y}
                r={activeIndex === pt.index ? 5 : plottedPoints.length <= 16 ? 2.75 : 0}
                fill="var(--primary)"
                stroke="var(--card)"
                strokeWidth={activeIndex === pt.index ? 2 : 1.5}
              />
            ))}

            {activePoint ? (
              <line
                x1={activePoint.x}
                y1={PAD_TOP}
                x2={activePoint.x}
                y2={PAD_TOP + PLOT_HEIGHT}
                stroke="var(--primary)"
                strokeWidth={1}
                strokeDasharray="3 3"
                strokeOpacity={0.6}
              />
            ) : null}

            {activePoint && activePoint.ySecondary !== null ? (
              <circle
                cx={activePoint.x}
                cy={activePoint.ySecondary}
                r={3.5}
                fill="var(--muted-foreground)"
                stroke="var(--card)"
                strokeWidth={1.5}
              />
            ) : null}

            {xTickIndices.map((idx) => (
              <text
                key={`xlabel-${idx}`}
                x={xFor(idx)}
                y={SVG_HEIGHT - 12}
                textAnchor={idx === 0 ? 'start' : idx === data.length - 1 ? 'end' : 'middle'}
                fill="var(--muted-foreground)"
                fontSize={11}
                style={{ fontVariantNumeric: 'tabular-nums' }}
              >
                {data[idx]?.label}
              </text>
            ))}
          </g>
        </svg>

        {activePoint ? (
          <div
            className="pointer-events-none absolute z-10 min-w-32 rounded-lg border border-border bg-popover px-3 py-2 text-xs text-popover-foreground shadow-md"
            style={tooltipStyle}
          >
            <p className="font-semibold text-foreground">{activePoint.label}</p>
            <p className="mt-1 flex items-center justify-between gap-3">
              <span className="flex items-center gap-1.5 text-muted-foreground">
                <span className="size-2 shrink-0 rounded-full bg-primary" aria-hidden="true" />
                {valueLabel ?? ''}
              </span>
              <span className="font-semibold text-foreground tabular-nums">
                {formatVal(activePoint.value)}
              </span>
            </p>
            {typeof activePoint.secondary === 'number' && secondaryLabel ? (
              <p className="mt-0.5 flex items-center justify-between gap-3">
                <span className="flex items-center gap-1.5 text-muted-foreground">
                  <span
                    className="size-2 shrink-0 rounded-full bg-muted-foreground/70"
                    aria-hidden="true"
                  />
                  {secondaryLabel}
                </span>
                <span className="font-medium text-foreground tabular-nums">
                  {new Intl.NumberFormat().format(activePoint.secondary)}
                </span>
              </p>
            ) : null}
          </div>
        ) : null}

        <p className="sr-only" aria-live="polite">
          {activeAnnouncement}
        </p>
      </div>

      {valueLabel || (hasSecondary && secondaryLabel) ? (
        <div className="flex flex-wrap items-center gap-4 text-xs text-muted-foreground">
          {valueLabel ? (
            <span className="inline-flex items-center gap-1.5">
              <span className="h-0.5 w-3 rounded-full bg-primary" aria-hidden="true" />
              {valueLabel}
            </span>
          ) : null}
          {hasSecondary && secondaryLabel ? (
            <span className="inline-flex items-center gap-1.5">
              <span
                className="h-0 w-3 border-t-2 border-dashed border-muted-foreground/70"
                aria-hidden="true"
              />
              {secondaryLabel}
            </span>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

export default AreaLineChart;

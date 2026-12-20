<script lang="ts" module>
  export interface AreaLinePoint {
    label: string;
    value: number;
    secondary?: number;
  }
</script>

<script lang="ts">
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

  const SVG_WIDTH = 640;
  const SVG_HEIGHT = 240;
  const PAD_LEFT = 64;
  const PAD_RIGHT = 18;
  const PAD_TOP = 20;
  const PAD_BOTTOM = 36;
  const PLOT_WIDTH = SVG_WIDTH - PAD_LEFT - PAD_RIGHT;
  const PLOT_HEIGHT = SVG_HEIGHT - PAD_TOP - PAD_BOTTOM;

  let svgEl = $state<SVGSVGElement | null>(null);
  let activeIndex = $state<number | null>(null);

  const hasSecondary = $derived(
    data.some((point) => typeof point.secondary === 'number' && Number.isFinite(point.secondary)),
  );

  const maxPrimary = $derived.by(() => {
    let max = 0;
    for (const point of data) {
      if (Number.isFinite(point.value) && point.value > max) {
        max = point.value;
      }
    }
    return max > 0 ? max * 1.12 : 1;
  });

  const maxSecondary = $derived.by(() => {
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
  });

  function formatVal(value: number): string {
    if (formatValue) {
      return formatValue(value);
    }
    return new Intl.NumberFormat().format(value);
  }

  function formatAxisTick(value: number): string {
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

  function xFor(index: number): number {
    const count = data.length;
    if (count <= 1) {
      return PAD_LEFT + PLOT_WIDTH / 2;
    }
    return PAD_LEFT + (index / (count - 1)) * PLOT_WIDTH;
  }

  function yPrimaryFor(value: number): number {
    const safe = Number.isFinite(value) ? Math.max(0, value) : 0;
    const ratio = safe / maxPrimary;
    return PAD_TOP + PLOT_HEIGHT - ratio * PLOT_HEIGHT;
  }

  function ySecondaryFor(value: number): number {
    const safe = Number.isFinite(value) ? Math.max(0, value) : 0;
    const ratio = safe / maxSecondary;
    return PAD_TOP + PLOT_HEIGHT - ratio * PLOT_HEIGHT;
  }

  interface PlottedPoint extends AreaLinePoint {
    index: number;
    x: number;
    y: number;
    ySecondary: number | null;
  }

  const plottedPoints = $derived<PlottedPoint[]>(
    data.map((point, index) => ({
      ...point,
      index,
      x: xFor(index),
      y: yPrimaryFor(point.value),
      ySecondary:
        typeof point.secondary === 'number' && Number.isFinite(point.secondary)
          ? ySecondaryFor(point.secondary)
          : null,
    })),
  );

  const linePath = $derived.by(() => {
    if (plottedPoints.length === 0) {
      return '';
    }
    return plottedPoints
      .map((pt, idx) => `${idx === 0 ? 'M' : 'L'} ${pt.x.toFixed(2)} ${pt.y.toFixed(2)}`)
      .join(' ');
  });

  const areaPath = $derived.by(() => {
    const pts = plottedPoints;
    if (pts.length === 0) {
      return '';
    }
    const baseY = (PAD_TOP + PLOT_HEIGHT).toFixed(2);
    if (pts.length === 1) {
      const only = pts[0]!;
      return `M ${(only.x - 16).toFixed(2)} ${baseY} L ${(only.x - 16).toFixed(2)} ${only.y.toFixed(2)} L ${(only.x + 16).toFixed(2)} ${only.y.toFixed(2)} L ${(only.x + 16).toFixed(2)} ${baseY} Z`;
    }
    const first = pts[0]!;
    const last = pts[pts.length - 1]!;
    return `${linePath} L ${last.x.toFixed(2)} ${baseY} L ${first.x.toFixed(2)} ${baseY} Z`;
  });

  const secondaryPath = $derived.by(() => {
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
  });

  const yTicks = $derived.by(() => {
    const steps = 3;
    return Array.from({ length: steps + 1 }, (_, step) => {
      const ratio = step / steps;
      const value = maxPrimary * (1 - ratio);
      const y = PAD_TOP + ratio * PLOT_HEIGHT;
      return { value, y, label: formatAxisTick(value) };
    });
  });

  const xTickIndices = $derived.by<number[]>(() => {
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
  });

  const activePoint = $derived<PlottedPoint | null>(
    activeIndex === null ? null : (plottedPoints[activeIndex] ?? null),
  );

  /** Text announced by the polite live region during keyboard navigation. */
  const activeAnnouncement = $derived.by(() => {
    const pt = activePoint;
    if (!pt) {
      return '';
    }
    const parts = [`${pt.label}: ${formatVal(pt.value)}`];
    if (typeof pt.secondary === 'number' && Number.isFinite(pt.secondary)) {
      const formatted = new Intl.NumberFormat().format(pt.secondary);
      parts.push(`${secondaryLabel ?? ''} ${formatted}`.trim());
    }
    return parts.join(', ');
  });

  const tooltipStyle = $derived.by(() => {
    const pt = activePoint;
    if (!pt) {
      return '';
    }
    const leftPct = (pt.x / SVG_WIDTH) * 100;
    const topPct = (pt.y / SVG_HEIGHT) * 100;
    const clampedLeft = Math.min(82, Math.max(18, leftPct));
    return `left: ${clampedLeft.toFixed(2)}%; top: ${Math.max(6, topPct - 8).toFixed(2)}%; transform: translate(-50%, -100%);`;
  });

  function pointRadius(index: number): number {
    if (activeIndex === index) {
      return 5;
    }
    return plottedPoints.length <= 16 ? 2.75 : 0;
  }

  function anchorFor(index: number): 'start' | 'middle' | 'end' {
    if (index === 0) {
      return 'start';
    }
    return index === data.length - 1 ? 'end' : 'middle';
  }

  function updateIndexFromClientX(clientX: number): void {
    if (!svgEl || plottedPoints.length === 0) {
      return;
    }
    const rect = svgEl.getBoundingClientRect();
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
    activeIndex = nearest;
  }

  function onPointerMove(event: PointerEvent): void {
    updateIndexFromClientX(event.clientX);
  }

  function onPointerLeave(): void {
    activeIndex = null;
  }

  function onFocus(): void {
    if (data.length > 0 && activeIndex === null) {
      activeIndex = data.length - 1;
    }
  }

  function onBlur(): void {
    activeIndex = null;
  }

  function onKeydown(event: KeyboardEvent): void {
    const count = data.length;
    if (count === 0) {
      return;
    }
    if (event.key === 'ArrowRight') {
      event.preventDefault();
      activeIndex = activeIndex === null ? 0 : Math.min(count - 1, activeIndex + 1);
    } else if (event.key === 'ArrowLeft') {
      event.preventDefault();
      activeIndex = activeIndex === null ? count - 1 : Math.max(0, activeIndex - 1);
    } else if (event.key === 'Home') {
      event.preventDefault();
      activeIndex = 0;
    } else if (event.key === 'End') {
      event.preventDefault();
      activeIndex = count - 1;
    } else if (event.key === 'Escape') {
      activeIndex = null;
    }
  }
</script>

{#if data.length === 0}
  <div
    class="flex min-h-48 items-center justify-center rounded-lg border border-dashed border-border px-4 py-10 text-center text-sm text-muted-foreground"
  >
    {emptyLabel ?? '—'}
  </div>
{:else}
  <div class="grid gap-3">
    <!--
      The chart is a single roving-focus target: arrow keys move the active
      point and the polite live region announces it. The wrapper is a named
      group rather than a widget, so a noninteractive tabindex is intentional.
    -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="relative rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      tabindex="0"
      role="group"
      aria-label={ariaLabel}
      onfocus={onFocus}
      onblur={onBlur}
      onkeydown={onKeydown}
    >
      <svg
        bind:this={svgEl}
        viewBox="0 0 {SVG_WIDTH} {SVG_HEIGHT}"
        role="img"
        aria-label={ariaLabel}
        class="h-auto w-full touch-pan-y select-none overflow-visible"
        onpointermove={onPointerMove}
        onpointerleave={onPointerLeave}
      >
        <g aria-hidden="true">
          {#each yTicks as tick (tick.y)}
            <line
              x1={PAD_LEFT}
              y1={tick.y}
              x2={SVG_WIDTH - PAD_RIGHT}
              y2={tick.y}
              stroke="var(--border)"
              stroke-width="1"
              stroke-dasharray="4 4"
            />
            <text
              x={PAD_LEFT - 10}
              y={tick.y + 4}
              text-anchor="end"
              fill="var(--muted-foreground)"
              font-size="11"
              style="font-variant-numeric: tabular-nums"
            >
              {tick.label}
            </text>
          {/each}

          <line
            x1={PAD_LEFT}
            y1={PAD_TOP + PLOT_HEIGHT}
            x2={SVG_WIDTH - PAD_RIGHT}
            y2={PAD_TOP + PLOT_HEIGHT}
            stroke="var(--border)"
            stroke-width="1"
          />

          <path
            d={areaPath}
            style="fill: color-mix(in srgb, var(--primary) 18%, transparent)"
          />

          {#if secondaryPath}
            <path
              d={secondaryPath}
              fill="none"
              stroke="var(--muted-foreground)"
              stroke-width="1.5"
              stroke-dasharray="4 4"
              stroke-opacity="0.7"
              stroke-linejoin="round"
              stroke-linecap="round"
            />
          {/if}

          <path
            d={linePath}
            fill="none"
            stroke="var(--primary)"
            stroke-width="2.25"
            stroke-linejoin="round"
            stroke-linecap="round"
          />

          {#each plottedPoints as pt (pt.index)}
            <circle
              cx={pt.x}
              cy={pt.y}
              r={pointRadius(pt.index)}
              fill="var(--primary)"
              stroke="var(--card)"
              stroke-width={activeIndex === pt.index ? 2 : 1.5}
            />
          {/each}

          {#if activePoint}
            <line
              x1={activePoint.x}
              y1={PAD_TOP}
              x2={activePoint.x}
              y2={PAD_TOP + PLOT_HEIGHT}
              stroke="var(--primary)"
              stroke-width="1"
              stroke-dasharray="3 3"
              stroke-opacity="0.6"
            />
          {/if}

          {#if activePoint && activePoint.ySecondary !== null}
            <circle
              cx={activePoint.x}
              cy={activePoint.ySecondary}
              r="3.5"
              fill="var(--muted-foreground)"
              stroke="var(--card)"
              stroke-width="1.5"
            />
          {/if}

          {#each xTickIndices as idx (idx)}
            <text
              x={xFor(idx)}
              y={SVG_HEIGHT - 12}
              text-anchor={anchorFor(idx)}
              fill="var(--muted-foreground)"
              font-size="11"
              style="font-variant-numeric: tabular-nums"
            >
              {data[idx]?.label}
            </text>
          {/each}
        </g>
      </svg>

      {#if activePoint}
        <div
          class="pointer-events-none absolute z-10 min-w-32 rounded-lg border border-border bg-popover px-3 py-2 text-xs text-popover-foreground shadow-md"
          style={tooltipStyle}
        >
          <p class="font-semibold text-foreground">{activePoint.label}</p>
          <p class="mt-1 flex items-center justify-between gap-3">
            <span class="flex items-center gap-1.5 text-muted-foreground">
              <span class="size-2 shrink-0 rounded-full bg-primary" aria-hidden="true"></span>
              {valueLabel ?? ''}
            </span>
            <span class="font-semibold text-foreground tabular-nums">
              {formatVal(activePoint.value)}
            </span>
          </p>
          {#if typeof activePoint.secondary === 'number' && Number.isFinite(activePoint.secondary) && secondaryLabel}
            <p class="mt-0.5 flex items-center justify-between gap-3">
              <span class="flex items-center gap-1.5 text-muted-foreground">
                <span class="size-2 shrink-0 rounded-full bg-muted-foreground/70" aria-hidden="true"
                ></span>
                {secondaryLabel}
              </span>
              <span class="font-medium text-foreground tabular-nums">
                {new Intl.NumberFormat().format(activePoint.secondary)}
              </span>
            </p>
          {/if}
        </div>
      {/if}

      <p class="sr-only" aria-live="polite">{activeAnnouncement}</p>
    </div>

    {#if valueLabel || (hasSecondary && secondaryLabel)}
      <div class="flex flex-wrap items-center gap-4 text-xs text-muted-foreground">
        {#if valueLabel}
          <span class="inline-flex items-center gap-1.5">
            <span class="h-0.5 w-3 rounded-full bg-primary" aria-hidden="true"></span>
            {valueLabel}
          </span>
        {/if}
        {#if hasSecondary && secondaryLabel}
          <span class="inline-flex items-center gap-1.5">
            <span
              class="h-0 w-3 border-t-2 border-dashed border-muted-foreground/70"
              aria-hidden="true"
            ></span>
            {secondaryLabel}
          </span>
        {/if}
      </div>
    {/if}
  </div>
{/if}

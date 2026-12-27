/**
 * v1.2 dashboard & analytics chart view-model and page-prop contracts.
 *
 * Extends the generated/core contracts in `./pages` without mutating them.
 */
import type {
  AnalyticsPageProps,
  DashboardMetricsDto,
  DashboardPageProps,
  DashboardRevenuePointDto,
  ThemePreset,
} from './pages';

export interface DashboardTargetsDto {
  mrrTargetMinor: number;
  periodRevenueTargetMinor: number;
  conversionTargetPct: number;
  refundCeilingPct: number;
  storageQuotaBytes: number;
}

export interface DashboardMetricsV12Dto extends DashboardMetricsDto {
  dataAsOf?: string | null;
  periodRevenueMinor?: number;
  previousPeriodRevenueMinor?: number;
  previousMrrMinor?: number;
  previousActiveProjects?: number;
  previousMembersCount?: number;
  previousUnreadNotifications?: number;
  previousRevenueSeries?: DashboardRevenuePointDto[];
  targets?: DashboardTargetsDto;
}

export interface DashboardPageV12Props extends Omit<DashboardPageProps, 'metrics'> {
  metrics?: DashboardMetricsV12Dto | null;
}

export interface AnalyticsCohortV12Dto {
  cohort: string;
  size: number;
  w1: number | null;
  w2: number | null;
  w3: number | null;
  w4: number | null;
}

export interface AnalyticsPageV12Props extends Omit<AnalyticsPageProps, 'cohorts'> {
  dataAsOf?: string | null;
  previousKpis?: Partial<AnalyticsPageProps['kpis']> | null;
  previousTimeseries?: AnalyticsPageProps['timeseries'] | null;
  cohorts: AnalyticsCohortV12Dto[];
}

export type ChartEntityTone = 'accent' | 'money' | 'neutral';

export type DeltaDirection = 'higher-is-better' | 'lower-is-better' | 'neutral';

export interface DeltaBadgeModel {
  kind: 'delta' | 'small-base' | 'flat' | 'none';
  tone: 'positive' | 'negative' | 'neutral';
  trend: 'up' | 'down' | 'flat';
  symbol: '▲' | '▼' | '±' | '';
  label: string;
  pct: number | null;
  previousFormatted: string;
}

export interface ChartThemeTokens {
  isDark: boolean;
  preset: ThemePreset;
  primary: string;
  primaryForeground: string;
  foreground: string;
  mutedForeground: string;
  border: string;
  card: string;
  muted: string;
  destructive: string;
  background: string;
  success: string;
  warning: string;
  info: string;
  money: string;
  accent: string;
  neutral: string;
  tooltipBg: string;
  tooltipBorder: string;
  tooltipText: string;
  tooltipMuted: string;
  gridLine: string;
  fontFamily: string;
}

export interface TimeSeriesPoint {
  label: string;
  value: number;
  partial?: boolean;
}

export interface RankedBarItem {
  id: string;
  label: string;
  value: number;
  sharePct?: number;
  count?: number;
  meta?: string;
}

export interface BulletItem {
  id: string;
  label: string;
  value: number;
  target: number;
  max?: number;
  ranges?: [number, number, number];
  polarity?: 'higher-is-better' | 'lower-is-better';
  formattedValue: string;
  formattedTarget: string;
  directionCue?: string;
}

export interface SegmentedShareItem {
  id: string;
  label: string;
  value: number;
  sharePct?: number;
  formattedValue?: string;
  count?: number;
}

export type CohortRowDatum = AnalyticsCohortV12Dto;

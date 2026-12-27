import { useCallback, useMemo } from 'react';
import { useShell } from '@/hooks/useShell';
import {
  formatDate as formatDateValue,
  formatMoney as formatMoneyValue,
  formatNumber as formatNumberValue,
  translate,
} from '@/lib/i18n';
import type { LocaleDto, Money } from '@/types/generated';

/*
 * Chart and dashboard copy for Dashboard v1.2 and Analytics v1.2.
 *
 * Kept in its own module (like `lib/i18n-admin.ts`) so the chart vocabulary
 * stays reviewable in one place: short labels for the screen, one or two word
 * baselines next to numbers, and sentences only in tooltips, empty states and
 * screen-reader text.
 */

/**
 * English chart catalog. Labels are deliberately terse so they fit next to a
 * number; anything explanatory lives in a `*Tooltip` or `a11y` key.
 */
export const chartsEnMessages: Readonly<Record<string, string>> = {
  // Freshness and baselines
  'charts.freshness.updatedNow': 'Updated now',
  'charts.freshness.updatedAt': 'Updated {time}',
  'charts.freshness.dataAsOfTooltip': 'Data as of {time}.',
  'charts.baseline.vsPrevPeriod': 'vs prev',
  'charts.baseline.vsTarget': 'vs target',
  'charts.baseline.ofTotal': 'of {total}',
  'charts.baseline.noBaseline': 'No baseline',
  'charts.delta.was': 'was {value}',
  'charts.delta.flat': '±0%',
  'charts.delta.over999': '10×+',
  'charts.delta.lowerIsBetter': 'lower is better',
  'charts.delta.higherIsBetter': 'higher is better',

  // Series, states and accessibility
  'charts.series.thisPeriod': 'This period',
  'charts.series.previousPeriod': 'Previous period',
  'charts.series.partialPeriod': 'Partial period',
  'charts.series.target': 'Target',
  'charts.series.actual': 'Actual',
  'charts.series.ceiling': 'Ceiling',
  'charts.empty.noData': 'No data',
  'charts.empty.missing': 'Missing',
  'charts.empty.pendingWeek': 'Pending week',
  'charts.share.belowThreshold': '<0.1%',
  'charts.share.ofTotal': '{share} of total',
  'charts.a11y.keyboardHint': 'Use the arrow keys to move between points.',
  'charts.a11y.pointSummary': '{label}: {value}',
  'charts.a11y.pointWithPrev': '{label}: {value}, previous {previous}',
  'charts.a11y.sparkline': '{label} trend',
  'charts.a11y.bullet': '{label}: {value} of {target} target',
  'charts.a11y.heatmap': 'Heatmap of cohort retention by week',
  'charts.a11y.shareBar': 'Share of total',

  // Cohort heatmap
  'charts.cohort.tierHealthy': '≥70%',
  'charts.cohort.tierWatch': '40–69%',
  'charts.cohort.tierLow': '<40%',
  'charts.cohort.tierMissing': 'Pending',
  'charts.cohort.sizeLabel': '{count} accounts',
  'charts.cohort.cellTooltip': '{cohort} · {week}: {value} of {size}',
  'charts.cohort.missingTooltip': '{cohort} · {week}: pending',

  // Dashboard v1.2
  'charts.dashboard.kpiStripLabel': 'Key metrics',
  'charts.dashboard.kpi.periodRevenue': 'Revenue',
  'charts.dashboard.kpi.mrrTooltip': 'Monthly recurring revenue from active subscriptions.',
  'charts.dashboard.kpi.periodRevenueTooltip':
    'Revenue received in the selected period, net of refunds.',
  'charts.dashboard.kpi.activeProjectsTooltip':
    'Projects with activity in the last 30 days, of {total}.',
  'charts.dashboard.kpi.unreadTooltip':
    'Unread notifications awaiting review. Active API keys: {keys}.',
  'charts.dashboard.targets.title': 'Targets',
  'charts.dashboard.targets.periodRevenue': 'Revenue',
  'charts.dashboard.targets.conversion': 'Conversion',
  'charts.dashboard.targets.refundRate': 'Refund rate',
  'charts.dashboard.providerClickHint': 'Click a provider to open Analytics filtered by it.',
  'charts.dashboard.metricTrendTitle': '{metric} trend',
  'charts.dashboard.eventsCount': '{count} events',
  'charts.dashboard.storageSummary': '{size} used across {count} files',
  'charts.dashboard.membersSummary': '{count} members',

  // Analytics v1.2
  'charts.analytics.allProvidersDefinition':
    'Includes Stripe, Woovi, Polar, AbacatePay and unmapped providers.',
  'charts.analytics.activeFilters': 'Active filters',
  'charts.analytics.clearProvider': 'Clear provider',
  'charts.analytics.resetFilters': 'Reset filters',
  'charts.analytics.shareTitle': 'Share of revenue',
  'charts.analytics.funnelStepRate': '{rate} of funnel peak',
  'charts.analytics.kpi.mrrTooltip': 'Monthly recurring revenue at the end of the period.',
  'charts.analytics.kpi.arpuTooltip': 'Average revenue per active user.',
  'charts.analytics.kpi.churnTooltip':
    'Canceled share of non-incomplete subscriptions. Lower is better.',
  'charts.analytics.kpi.conversionTooltip':
    'Unique experiment conversions divided by unique exposures.',
  'charts.analytics.kpi.activeUsersTooltip': 'Total members in the active workspace.',
  'charts.analytics.kpi.netRevenueTooltip': 'Settled revenue in the period, net of refunds.',
  'charts.analytics.experiment.winner': 'Winner',
  'charts.analytics.experiment.lift': '{lift} lift',
  'charts.analytics.experiment.smallSample': 'Small sample. Read with caution.',
};

/**
 * Brazilian Portuguese (`pt-BR`) chart catalog, with the same keys as the
 * English one. Uses "você"-style phrasing and never European Portuguese.
 */
export const chartsPtBrMessages: Readonly<Record<string, string>> = {
  // Freshness and baselines
  'charts.freshness.updatedNow': 'Atualizado agora',
  'charts.freshness.updatedAt': 'Atualizado {time}',
  'charts.freshness.dataAsOfTooltip': 'Dados até {time}.',
  'charts.baseline.vsPrevPeriod': 'vs anterior',
  'charts.baseline.vsTarget': 'vs meta',
  'charts.baseline.ofTotal': 'de {total}',
  'charts.baseline.noBaseline': 'Sem base',
  'charts.delta.was': 'era {value}',
  'charts.delta.flat': '±0%',
  'charts.delta.over999': '10×+',
  'charts.delta.lowerIsBetter': 'menor é melhor',
  'charts.delta.higherIsBetter': 'maior é melhor',

  // Series, states and accessibility
  'charts.series.thisPeriod': 'Este período',
  'charts.series.previousPeriod': 'Período anterior',
  'charts.series.partialPeriod': 'Período parcial',
  'charts.series.target': 'Meta',
  'charts.series.actual': 'Realizado',
  'charts.series.ceiling': 'Teto',
  'charts.empty.noData': 'Sem dados',
  'charts.empty.missing': 'Ausente',
  'charts.empty.pendingWeek': 'Semana pendente',
  'charts.share.belowThreshold': '<0,1%',
  'charts.share.ofTotal': '{share} do total',
  'charts.a11y.keyboardHint': 'Use as setas para navegar entre os pontos.',
  'charts.a11y.pointSummary': '{label}: {value}',
  'charts.a11y.pointWithPrev': '{label}: {value}, anterior {previous}',
  'charts.a11y.sparkline': 'Tendência de {label}',
  'charts.a11y.bullet': '{label}: {value} de {target} de meta',
  'charts.a11y.heatmap': 'Mapa de calor de retenção por semana',
  'charts.a11y.shareBar': 'Participação no total',

  // Cohort heatmap
  'charts.cohort.tierHealthy': '≥70%',
  'charts.cohort.tierWatch': '40–69%',
  'charts.cohort.tierLow': '<40%',
  'charts.cohort.tierMissing': 'Pendente',
  'charts.cohort.sizeLabel': '{count} contas',
  'charts.cohort.cellTooltip': '{cohort} · {week}: {value} de {size}',
  'charts.cohort.missingTooltip': '{cohort} · {week}: pendente',

  // Dashboard v1.2
  'charts.dashboard.kpiStripLabel': 'Indicadores principais',
  'charts.dashboard.kpi.periodRevenue': 'Receita',
  'charts.dashboard.kpi.mrrTooltip': 'Receita recorrente mensal das assinaturas ativas.',
  'charts.dashboard.kpi.periodRevenueTooltip':
    'Receita recebida no período selecionado, líquida de reembolsos.',
  'charts.dashboard.kpi.activeProjectsTooltip':
    'Projetos com atividade nos últimos 30 dias, de {total}.',
  'charts.dashboard.kpi.unreadTooltip':
    'Notificações não lidas pendentes. Chaves de API ativas: {keys}.',
  'charts.dashboard.targets.title': 'Metas',
  'charts.dashboard.targets.periodRevenue': 'Receita',
  'charts.dashboard.targets.conversion': 'Conversão',
  'charts.dashboard.targets.refundRate': 'Taxa de reembolso',
  'charts.dashboard.providerClickHint': 'Clique em um provedor para abrir Analytics filtrado.',
  'charts.dashboard.metricTrendTitle': 'Tendência de {metric}',
  'charts.dashboard.eventsCount': '{count} eventos',
  'charts.dashboard.storageSummary': '{size} usados em {count} arquivos',
  'charts.dashboard.membersSummary': '{count} membros',

  // Analytics v1.2
  'charts.analytics.allProvidersDefinition':
    'Inclui Stripe, Woovi, Polar, AbacatePay e provedores não mapeados.',
  'charts.analytics.activeFilters': 'Filtros ativos',
  'charts.analytics.clearProvider': 'Remover provedor',
  'charts.analytics.resetFilters': 'Limpar filtros',
  'charts.analytics.shareTitle': 'Participação na receita',
  'charts.analytics.funnelStepRate': '{rate} do topo do funil',
  'charts.analytics.kpi.mrrTooltip': 'Receita recorrente mensal no fim do período.',
  'charts.analytics.kpi.arpuTooltip': 'Receita média por usuário ativo.',
  'charts.analytics.kpi.churnTooltip':
    'Percentual de assinaturas canceladas sobre o total não incompleto. Menor é melhor.',
  'charts.analytics.kpi.conversionTooltip':
    'Conversões únicas em experimentos divididas pelas exposições únicas.',
  'charts.analytics.kpi.activeUsersTooltip': 'Total de membros no workspace ativo.',
  'charts.analytics.kpi.netRevenueTooltip':
    'Receita confirmada no período, líquida de reembolsos.',
  'charts.analytics.experiment.winner': 'Vencedor',
  'charts.analytics.experiment.lift': '{lift} de ganho',
  'charts.analytics.experiment.smallSample': 'Amostra pequena. Interprete com cautela.',
};

/** Chart catalogs by normalized tag, including primary-subtag aliases. */
const chartCatalogs: Readonly<Record<string, Readonly<Record<string, string>>>> = {
  en: chartsEnMessages,
  pt: chartsPtBrMessages,
  'pt-br': chartsPtBrMessages,
};

function normalizeLocaleTag(locale: string): string {
  return locale.trim().replace(/_/g, '-').toLowerCase();
}

function primarySubtag(tag: string): string {
  return tag.split('-')[0] ?? tag;
}

/**
 * Chart catalog for `locale`, matched on the exact tag first and then on the
 * primary subtag (`pt-BR`, `pt_PT` and `pt` all resolve to Brazilian
 * Portuguese, since that is the only Portuguese catalog shipped).
 */
function chartMessagesForLocale(locale: string): Readonly<Record<string, string>> | undefined {
  const tag = normalizeLocaleTag(locale);
  if (tag === '') {
    return undefined;
  }
  const exact = chartCatalogs[tag];
  if (exact !== undefined) {
    return exact;
  }
  const base = primarySubtag(tag);
  if (base !== tag) {
    return chartCatalogs[base];
  }
  return undefined;
}

function interpolate(template: string, params?: Record<string, string | number>): string {
  if (!params) {
    return template;
  }
  return template.replace(/\{(\w+)\}/g, (match, token: string) => {
    if (!Object.prototype.hasOwnProperty.call(params, token)) {
      return match;
    }
    const value = params[token];
    return value === undefined ? match : String(value);
  });
}

/**
 * Translate a chart key: the chart catalog for `localeDto.locale` (exact tag,
 * then primary subtag), then `localeDto.fallbackLocale`, then the English chart
 * catalog, and finally the shared `translate` catalog so chart screens degrade
 * to the app's own copy instead of a raw key.
 */
export function translateChart(
  localeDto: Pick<LocaleDto, 'locale' | 'fallbackLocale'>,
  key: string,
  params?: Record<string, string | number>,
): string {
  const template =
    chartMessagesForLocale(localeDto.locale)?.[key] ??
    chartMessagesForLocale(localeDto.fallbackLocale)?.[key] ??
    chartsEnMessages[key];
  if (template === undefined) {
    return translate(localeDto, key, params);
  }
  return interpolate(template, params);
}

/**
 * Chart copy and formatters bound to the shell's resolved locale contract.
 * `tc` reads the chart catalog, `t` the app catalog.
 */
export function useChartI18n() {
  const { shell } = useShell();
  const locale: LocaleDto = shell.locale;

  const tc = useCallback(
    (key: string, params?: Record<string, string | number>): string =>
      translateChart(locale, key, params),
    [locale],
  );

  const t = useCallback(
    (key: string, params?: Record<string, string | number>): string =>
      translate(locale, key, params),
    [locale],
  );

  const formatDate = useCallback(
    (iso: string | null | undefined, options?: Intl.DateTimeFormatOptions): string =>
      formatDateValue(iso, locale, options),
    [locale],
  );

  const formatNumber = useCallback(
    (value: number, options?: Intl.NumberFormatOptions): string =>
      formatNumberValue(value, locale, options),
    [locale],
  );

  const formatMoney = useCallback(
    (money: Money, options?: Intl.NumberFormatOptions): string =>
      formatMoneyValue(money, locale, options),
    [locale],
  );

  return useMemo(
    () => ({ locale, tc, t, formatDate, formatNumber, formatMoney }),
    [locale, tc, t, formatDate, formatNumber, formatMoney],
  );
}

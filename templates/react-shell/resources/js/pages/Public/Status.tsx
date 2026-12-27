import { useState } from 'react';
import { Head, Link, router } from '@inertiajs/react';
import {
  Activity,
  CheckCircle2,
  Database,
  Mail,
  RefreshCw,
  Server,
  TriangleAlert,
  Zap,
  type LucideIcon,
} from 'lucide-react';
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { PublicLayout } from '@/layouts/PublicLayout';
import { cn } from '@/lib/utils';
import type { StatusComponentDto, StatusPageProps } from '@/types/pages';

const COMPONENT_ICON_MAP: Record<string, LucideIcon> = {
  app: Server,
  database: Database,
  cache: Zap,
  mail: Mail,
};

const KNOWN_COMPONENT_KEYS = new Set(['app', 'database', 'cache', 'mail']);

function resolveComponentIcon(key: string): LucideIcon {
  return COMPONENT_ICON_MAP[key] ?? Activity;
}

export default function Status(props: StatusPageProps) {
  const { t, formatDate } = useI18n();
  const [refreshing, setRefreshing] = useState(false);

  const isOperational = props.overall === 'operational';
  const OverallIcon = isOperational ? CheckCircle2 : TriangleAlert;
  const formattedCheckedAt = formatDate(props.checkedAt) || props.checkedAt;

  function handleRefresh(): void {
    router.reload({
      onStart: () => setRefreshing(true),
      onFinish: () => setRefreshing(false),
    });
  }

  function resolveComponentLabel(component: StatusComponentDto): string {
    if (KNOWN_COMPONENT_KEYS.has(component.key)) {
      return t(`public.status.component.${component.key}`);
    }
    return component.label;
  }

  return (
    <PublicLayout appName={props.appName} maxWidth="4xl">
      <Head title={t('public.status.title')} />

      <div className="space-y-8">
        <header className="space-y-2">
          <h1 className="text-3xl font-semibold tracking-tight text-foreground sm:text-4xl">
            {t('public.status.title')}
          </h1>
          <p className="max-w-2xl text-base text-muted-foreground">
            {t('public.status.description', { app: props.appName })}
          </p>
        </header>

        <Card>
          <CardContent className="flex flex-col gap-5 p-6 sm:flex-row sm:items-center sm:justify-between">
            <div className="space-y-2">
              <Badge variant={isOperational ? 'success' : 'warning'} className="px-2.5 py-1 text-xs">
                <OverallIcon className="size-3.5" aria-hidden="true" />
                <span>{t(`public.status.badge.${props.overall}`)}</span>
              </Badge>

              <h2 className="text-xl font-semibold tracking-tight text-foreground">
                {t(`public.status.overall.${props.overall}`)}
              </h2>
              <p className="text-sm text-muted-foreground">
                {t(`public.status.overallDesc.${props.overall}`)}
              </p>
              <p className="text-xs tabular-nums text-muted-foreground">
                <time dateTime={props.checkedAt}>
                  {t('public.status.checkedAt', { date: formattedCheckedAt })}
                </time>
              </p>
            </div>

            <div className="shrink-0">
              <Button variant="outline" onClick={handleRefresh} disabled={refreshing}>
                <RefreshCw
                  className={cn('size-4', refreshing && 'animate-spin')}
                  aria-hidden="true"
                />
                <span>
                  {refreshing ? t('public.status.refreshing') : t('public.status.refresh')}
                </span>
              </Button>
            </div>
          </CardContent>
        </Card>

        <section aria-labelledby="status-components-heading" className="space-y-4">
          <h2
            id="status-components-heading"
            className="text-lg font-semibold tracking-tight text-foreground"
          >
            {t('public.status.componentsHeading')}
          </h2>

          <div className="grid gap-4 sm:grid-cols-2">
            {props.components.map((component) => {
              const ComponentIcon = resolveComponentIcon(component.key);
              const healthy = component.status === 'operational';
              const StatusIcon = healthy ? CheckCircle2 : TriangleAlert;

              return (
                <Card key={component.key}>
                  <CardHeader className="flex-row items-start justify-between gap-3 space-y-0 pb-3">
                    <div className="flex items-center gap-2.5">
                      <span
                        className="flex size-9 shrink-0 items-center justify-center rounded-lg border border-border bg-muted/40 text-foreground"
                        aria-hidden="true"
                      >
                        <ComponentIcon className="size-4" />
                      </span>
                      <CardTitle as="h3" className="text-base">
                        {resolveComponentLabel(component)}
                      </CardTitle>
                    </div>

                    <Badge variant={healthy ? 'success' : 'warning'} className="shrink-0">
                      <StatusIcon className="size-3" aria-hidden="true" />
                      <span>{t(`public.status.badge.${component.status}`)}</span>
                    </Badge>
                  </CardHeader>

                  <CardContent>
                    <CardDescription>{component.summary}</CardDescription>
                  </CardContent>
                </Card>
              );
            })}
          </div>
        </section>

        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border/80 pt-5 text-sm">
          <a
            href="/status?format=json"
            className="inline-flex min-h-9 items-center rounded-sm font-medium text-muted-foreground transition-colors hover:text-foreground hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            {t('public.status.jsonMonitorLink')}
          </a>

          <Link
            href="/contact"
            className="inline-flex min-h-9 items-center rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            {t('public.status.reportIssueLink')}
          </Link>
        </div>
      </div>
    </PublicLayout>
  );
}

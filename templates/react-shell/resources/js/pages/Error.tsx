import { Head, Link } from '@inertiajs/react';
import {
  ArrowLeft,
  CircleAlert,
  Clock,
  FileQuestion,
  Gauge,
  Home,
  LayoutDashboard,
  Lock,
  LogIn,
  RefreshCw,
  ServerCrash,
  ShieldBan,
  Wrench,
  type LucideIcon,
} from 'lucide-react';
import { Button } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import AppLayout from '@/layouts/AppLayout';
import AuthLayout from '@/layouts/AuthLayout';
import type { ErrorPageProps } from '@/types/pages';

interface ErrorMetadata {
  icon: LucideIcon;
  labelKey: string;
  titleKey: string;
  descriptionKey: string;
}

const primaryLinkClass =
  'inline-flex min-h-10 items-center justify-center gap-2 whitespace-nowrap rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background';

function metadataFor(statusCode: number): ErrorMetadata {
  switch (statusCode) {
    case 401:
      return {
        icon: Lock,
        labelKey: 'error.401.label',
        titleKey: 'error.401.title',
        descriptionKey: 'error.401.description',
      };
    case 403:
      return {
        icon: ShieldBan,
        labelKey: 'error.403.label',
        titleKey: 'error.403.title',
        descriptionKey: 'error.403.description',
      };
    case 404:
      return {
        icon: FileQuestion,
        labelKey: 'error.404.label',
        titleKey: 'error.404.title',
        descriptionKey: 'error.404.description',
      };
    case 419:
      return {
        icon: Clock,
        labelKey: 'error.419.label',
        titleKey: 'error.419.title',
        descriptionKey: 'error.419.description',
      };
    case 429:
      return {
        icon: Gauge,
        labelKey: 'error.429.label',
        titleKey: 'error.429.title',
        descriptionKey: 'error.429.description',
      };
    case 500:
      return {
        icon: ServerCrash,
        labelKey: 'error.500.label',
        titleKey: 'error.500.title',
        descriptionKey: 'error.500.description',
      };
    case 503:
      return {
        icon: Wrench,
        labelKey: 'error.503.label',
        titleKey: 'error.503.title',
        descriptionKey: 'error.503.description',
      };
    default:
      return {
        icon: CircleAlert,
        labelKey: 'error.generic.label',
        titleKey: 'error.generic.title',
        descriptionKey: 'error.generic.description',
      };
  }
}

type PrimaryAction = 'reload' | 'login' | 'dashboard' | 'home';

function primaryActionFor(statusCode: number, signedIn: boolean): PrimaryAction {
  if (statusCode === 401 && !signedIn) {
    return 'login';
  }
  if (statusCode === 419 || statusCode === 429 || statusCode === 500 || statusCode === 503) {
    return 'reload';
  }
  if (signedIn) {
    return 'dashboard';
  }
  return statusCode === 403 ? 'login' : 'home';
}

export default function Error({ error, status }: ErrorPageProps) {
  const { page, user } = useShell();
  const { t } = useI18n();

  const statusCode = error?.status ?? status ?? 500;
  const metadata = metadataFor(statusCode);
  const statusLabel = t(metadata.labelKey);
  const headline = t(metadata.titleKey);
  const description = t(metadata.descriptionKey);
  const requestedPath = (page.url ?? '/').split('?')[0] || '/';
  const signedIn = user !== null;
  const primaryAction = primaryActionFor(statusCode, signedIn);
  const StatusIcon = metadata.icon;

  function reloadPage(): void {
    if (typeof window !== 'undefined') {
      window.location.reload();
    }
  }

  function goBack(): void {
    if (typeof window === 'undefined') {
      return;
    }
    if (window.history.length > 1) {
      window.history.back();
    } else {
      window.location.assign(signedIn ? '/dashboard' : '/');
    }
  }

  const content = (
    <>
      <Head title={`${statusCode} · ${statusLabel}`} />

      <div className={signedIn ? 'mx-auto max-w-lg py-10 sm:py-16' : 'py-4'}>
        <div className="grid justify-items-center gap-4 text-center">
          <p className="inline-flex items-center gap-1.5 text-xs font-medium tabular-nums text-muted-foreground">
            <StatusIcon className="size-3.5 shrink-0" aria-hidden="true" />
            <span>
              {statusCode} · {statusLabel}
            </span>
          </p>

          <div className="grid gap-2">
            <h1 className="text-2xl font-semibold tracking-tight text-foreground">{headline}</h1>
            <p className="mx-auto max-w-md text-sm leading-relaxed text-muted-foreground">
              {description}
            </p>
          </div>

          <div className="mt-1 flex flex-wrap items-center justify-center gap-2.5">
            {primaryAction === 'reload' ? (
              <Button onClick={reloadPage}>
                <RefreshCw className="size-4" aria-hidden="true" />
                {t('error.reload')}
              </Button>
            ) : primaryAction === 'login' ? (
              <Link href="/login" className={primaryLinkClass}>
                <LogIn className="size-4" aria-hidden="true" />
                {t('error.signIn')}
              </Link>
            ) : primaryAction === 'dashboard' ? (
              <Link href="/dashboard" className={primaryLinkClass}>
                <LayoutDashboard className="size-4" aria-hidden="true" />
                {t('error.goToDashboard')}
              </Link>
            ) : (
              <Link href="/" className={primaryLinkClass}>
                <Home className="size-4" aria-hidden="true" />
                {t('error.goHome')}
              </Link>
            )}

            <Button variant="outline" onClick={goBack}>
              <ArrowLeft className="size-4" aria-hidden="true" />
              {t('error.goBack')}
            </Button>
          </div>

          <details className="mt-2 w-full max-w-md rounded-lg border border-border/60 bg-surface-subtle/50 px-3 py-2 text-start text-xs text-muted-foreground">
            <summary className="cursor-pointer select-none rounded-sm py-0.5 font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
              {t('error.details')}
            </summary>
            <p className="mt-2 text-[11px] font-medium text-muted-foreground">
              {t('error.requestedPath')}
            </p>
            <code className="mt-0.5 block break-all font-mono text-xs text-foreground">
              {requestedPath}
            </code>
          </details>
        </div>
      </div>
    </>
  );

  return signedIn ? <AppLayout>{content}</AppLayout> : <AuthLayout>{content}</AuthLayout>;
}

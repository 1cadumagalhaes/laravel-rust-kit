import { Head, Link } from '@inertiajs/react';
import { Building2, Calendar, Cookie, ExternalLink, FileText, Globe, Mail, ShieldCheck } from 'lucide-react';
import {
  Button,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { PublicLayout } from '@/layouts/PublicLayout';
import { openConsentPreferences } from '@/lib/telemetry';
import { isValidEmail } from '@/lib/validation';
import type { LegalDocumentProps } from '@/types/pages';

export interface LegalDocumentViewProps {
  document: LegalDocumentProps;
  kind: 'terms' | 'privacy';
}

const CONTROL_OR_WHITESPACE_RE = /[\u0000-\u0020\u007f]/;

function getSafeHttpUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (trimmed === '' || CONTROL_OR_WHITESPACE_RE.test(trimmed)) {
    return null;
  }
  const lower = trimmed.toLowerCase();
  if (!lower.startsWith('http://') && !lower.startsWith('https://')) {
    return null;
  }
  try {
    const parsed = new URL(trimmed);
    if (
      (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') ||
      parsed.username !== '' ||
      parsed.password !== '' ||
      parsed.hostname === ''
    ) {
      return null;
    }
    return parsed.href;
  } catch {
    return null;
  }
}

function getSafeMailtoHref(raw: string): string | null {
  const trimmed = raw.trim();
  if (trimmed === '' || CONTROL_OR_WHITESPACE_RE.test(trimmed) || !isValidEmail(trimmed)) {
    return null;
  }
  return `mailto:${trimmed}`;
}

export function LegalDocumentView({ document, kind }: LegalDocumentViewProps) {
  const { t } = useI18n();
  const { user } = useShell();

  const safeAppUrl = getSafeHttpUrl(document.meta.appUrl);
  const safeContactHref = getSafeMailtoHref(document.meta.contactEmail);
  const isPrivacy = kind === 'privacy';
  const HeaderIcon = isPrivacy ? ShieldCheck : FileText;

  return (
    <PublicLayout appName={document.meta.appName} maxWidth="4xl">
      <Head title={document.title} />

      <div className="space-y-8">
        <header className="space-y-5">
          <div className="space-y-2">
            <div className="inline-flex items-center gap-2 text-xs font-medium uppercase tracking-wider text-muted-foreground">
              <HeaderIcon className="size-4 text-primary" aria-hidden="true" />
              <span>{document.meta.appName}</span>
            </div>
            <h1 className="text-3xl font-semibold tracking-tight text-foreground sm:text-4xl">
              {document.title}
            </h1>
            <p className="max-w-3xl text-base leading-relaxed text-muted-foreground">
              {document.subtitle}
            </p>
          </div>

          <Card>
            <CardContent className="grid gap-4 p-5 sm:grid-cols-2 lg:grid-cols-4">
              <div className="space-y-1">
                <p className="flex items-center gap-1.5 text-xs font-medium text-muted-foreground">
                  <Calendar className="size-3.5 shrink-0" aria-hidden="true" />
                  <span>{t('public.legal.lastUpdated', { date: document.updatedAt })}</span>
                </p>
              </div>

              <div className="space-y-1">
                <p className="flex items-center gap-1.5 text-xs font-medium text-muted-foreground">
                  <Building2 className="size-3.5 shrink-0" aria-hidden="true" />
                  <span>{t('public.legal.companyLabel')}</span>
                </p>
                <p className="text-sm font-medium text-foreground">{document.meta.companyName}</p>
              </div>

              <div className="space-y-1">
                <p className="flex items-center gap-1.5 text-xs font-medium text-muted-foreground">
                  <Mail className="size-3.5 shrink-0" aria-hidden="true" />
                  <span>{t('public.legal.contactLabel')}</span>
                </p>
                {safeContactHref ? (
                  <a
                    href={safeContactHref}
                    className="block break-all text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                  >
                    {document.meta.contactEmail}
                  </a>
                ) : (
                  <p className="break-all text-sm font-medium text-foreground">
                    {document.meta.contactEmail}
                  </p>
                )}
              </div>

              <div className="space-y-1">
                <p className="flex items-center gap-1.5 text-xs font-medium text-muted-foreground">
                  <Globe className="size-3.5 shrink-0" aria-hidden="true" />
                  <span>{t('public.legal.websiteLabel')}</span>
                </p>
                {safeAppUrl ? (
                  <a
                    href={safeAppUrl}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="inline-flex max-w-full items-center gap-1 break-all text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                  >
                    <span className="truncate">{document.meta.appUrl}</span>
                    <ExternalLink className="size-3.5 shrink-0" aria-hidden="true" />
                  </a>
                ) : (
                  <p className="break-all text-sm font-medium text-foreground">
                    {document.meta.appUrl}
                  </p>
                )}
              </div>
            </CardContent>
          </Card>
        </header>

        {document.sections.length > 0 && (
          <nav
            aria-label={t('public.legal.contentsHeading')}
            className="rounded-xl border border-border bg-muted/30 p-5"
          >
            <h2 className="mb-3 text-sm font-semibold text-foreground">
              {t('public.legal.contentsHeading')}
            </h2>
            <ol className="grid gap-1.5 sm:grid-cols-2">
              {document.sections.map((section) => (
                <li key={section.id}>
                  <a
                    href={`#${section.id}`}
                    className="inline-flex min-h-8 items-center rounded-sm text-sm text-muted-foreground transition-colors hover:text-foreground hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                  >
                    {section.heading}
                  </a>
                </li>
              ))}
            </ol>
          </nav>
        )}

        <article className="space-y-8">
          {document.sections.map((section) => (
            <section
              key={section.id}
              id={section.id}
              className="scroll-mt-20 space-y-2.5 border-b border-border/60 pb-6 last:border-b-0 last:pb-0"
            >
              <h2 className="text-xl font-semibold tracking-tight text-foreground">
                {section.heading}
              </h2>
              <p className="whitespace-pre-line text-sm leading-relaxed text-muted-foreground sm:text-base">
                {section.body}
              </p>
            </section>
          ))}
        </article>

        <Card>
          <CardHeader className="pb-3">
            <CardTitle as="h2" className="text-base">
              {t('public.legal.relatedHeading')}
            </CardTitle>
          </CardHeader>
          <CardContent className="flex flex-wrap items-center gap-3">
            {isPrivacy ? (
              <>
                <Button variant="outline" size="sm" asChild>
                  <Link href="/terms">{t('public.legal.viewTerms')}</Link>
                </Button>
                <Button variant="outline" size="sm" asChild>
                  <Link href="/contact">{t('public.legal.contactUs')}</Link>
                </Button>
                {user !== null && user !== undefined && (
                  <Button variant="outline" size="sm" asChild>
                    <Link href="/settings/privacy">{t('public.legal.privacySettings')}</Link>
                  </Button>
                )}
                <Button variant="outline" size="sm" onClick={openConsentPreferences}>
                  <Cookie className="size-4" aria-hidden="true" />
                  <span>{t('public.legal.manageCookies')}</span>
                </Button>
              </>
            ) : (
              <>
                <Button variant="outline" size="sm" asChild>
                  <Link href="/privacy">{t('public.legal.viewPrivacy')}</Link>
                </Button>
                <Button variant="outline" size="sm" asChild>
                  <Link href="/contact">{t('public.legal.contactUs')}</Link>
                </Button>
              </>
            )}
          </CardContent>
        </Card>
      </div>
    </PublicLayout>
  );
}

export default LegalDocumentView;

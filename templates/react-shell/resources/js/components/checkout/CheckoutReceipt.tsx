import { useState } from 'react';
import { Link } from '@inertiajs/react';
import {
  ArrowLeft,
  Check,
  CheckCircle2,
  CircleAlert,
  Clock,
  Copy,
  QrCode,
} from 'lucide-react';
import { Badge, Button, Separator } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import type { BillingProviderId, PublicLeadGrantDto } from '@/types/billing';

export interface PixReceiptOutcome {
  leadId: string;
  status: string;
  thanksUrl: string | null;
  qrCode: string;
  amountFormatted?: string;
}

export interface GrantStatusMeta {
  variant: 'success' | 'warning' | 'destructive' | 'secondary';
  label: string;
  subtitle: string;
}

export interface CheckoutReceiptProps {
  grant?: PublicLeadGrantDto | null;
  grantStatusMeta?: GrantStatusMeta | null;
  pix?: PixReceiptOutcome | null;
  providerLabel: (id: BillingProviderId) => string;
  planName?: string;
  onBackToCheckout?: () => void;
}

const primaryLinkClass =
  'inline-flex min-h-11 items-center justify-center gap-2 rounded-lg bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10';
const outlineLinkClass =
  'inline-flex min-h-11 items-center justify-center gap-2 rounded-lg border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10';

export function CheckoutReceipt({
  grant = null,
  grantStatusMeta = null,
  pix = null,
  providerLabel,
  planName,
  onBackToCheckout,
}: CheckoutReceiptProps) {
  const { t, formatMoney, formatDate } = useI18n();
  const [refCopied, setRefCopied] = useState(false);
  const [pixCopied, setPixCopied] = useState(false);

  async function copyText(value: string, target: 'ref' | 'pix'): Promise<void> {
    if (!value) {
      return;
    }
    try {
      await navigator.clipboard.writeText(value);
      if (target === 'ref') {
        setRefCopied(true);
      } else {
        setPixCopied(true);
      }
    } catch {
      if (target === 'ref') {
        setRefCopied(false);
      } else {
        setPixCopied(false);
      }
    }
  }

  if (grant !== null && grantStatusMeta !== null) {
    const formattedAmount =
      grant.amountMinor === 0
        ? t('public.checkout.thanks.free')
        : formatMoney({ minorUnits: grant.amountMinor, currency: grant.currency });

    return (
      <div className="mx-auto grid w-full max-w-2xl gap-6">
        <div className="grid gap-2">
          <div className="flex flex-wrap items-center gap-3">
            <h1 className="text-2xl font-semibold tracking-tight text-foreground sm:text-3xl">
              {t('public.checkout.thanks.title')}
            </h1>
            <Badge variant={grantStatusMeta.variant}>
              {grant.status === 'granted' || grant.status === 'paid' ? (
                <CheckCircle2 className="size-3.5" aria-hidden="true" />
              ) : grant.status === 'pending' ? (
                <Clock className="size-3.5" aria-hidden="true" />
              ) : grant.status === 'failed' ? (
                <CircleAlert className="size-3.5" aria-hidden="true" />
              ) : null}
              <span>{grantStatusMeta.label}</span>
            </Badge>
          </div>
          <p className="text-sm text-muted-foreground sm:text-base">{grantStatusMeta.subtitle}</p>
        </div>

        <section
          aria-label={t('public.checkout.v2.receiptMeta')}
          className="overflow-hidden rounded-xl border border-border/80 bg-card"
        >
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border/70 bg-muted/35 px-6 py-4">
            <div className="grid gap-0.5">
              <span className="text-xs text-muted-foreground">
                {t('public.checkout.thanks.amount')}
              </span>
              <span className="text-2xl font-semibold tracking-tight tabular-nums text-foreground">
                {formattedAmount}
              </span>
            </div>

            <Button
              type="button"
              variant="outline"
              className="min-h-11 sm:min-h-10"
              onClick={() => {
                void copyText(grant.leadId, 'ref');
              }}
            >
              {refCopied ? (
                <Check className="size-4 text-success" aria-hidden="true" />
              ) : (
                <Copy className="size-4" aria-hidden="true" />
              )}
              <span>
                {refCopied
                  ? t('public.checkout.v2.receiptRefCopied')
                  : t('public.checkout.v2.copyReceiptRef')}
              </span>
            </Button>
          </div>

          <dl className="grid gap-3.5 p-6 text-sm">
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <dt className="text-muted-foreground">{t('public.checkout.thanks.leadId')}</dt>
              <dd className="break-all font-mono text-xs text-foreground">{grant.leadId}</dd>
            </div>
            <Separator />
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <dt className="text-muted-foreground">{t('public.checkout.thanks.email')}</dt>
              <dd className="break-all font-medium text-foreground">{grant.email}</dd>
            </div>
            {grant.name ? (
              <div className="flex flex-wrap items-baseline justify-between gap-2">
                <dt className="text-muted-foreground">{t('public.checkout.thanks.name')}</dt>
                <dd className="font-medium text-foreground">{grant.name}</dd>
              </div>
            ) : null}
            <Separator />
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <dt className="text-muted-foreground">{t('public.checkout.thanks.plan')}</dt>
              <dd className="font-medium text-foreground">{planName ?? grant.planCode}</dd>
            </div>
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <dt className="text-muted-foreground">{t('public.checkout.thanks.pricingMode')}</dt>
              <dd>
                <Badge variant="secondary">
                  {grant.pricingMode === 'pay_what_you_want'
                    ? t('public.checkout.pricePwyw')
                    : t('public.checkout.priceFixed')}
                </Badge>
              </dd>
            </div>
            {grant.provider ? (
              <div className="flex flex-wrap items-baseline justify-between gap-2">
                <dt className="text-muted-foreground">{t('public.checkout.thanks.provider')}</dt>
                <dd className="font-medium text-foreground">{providerLabel(grant.provider)}</dd>
              </div>
            ) : null}
            <Separator />
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <dt className="text-muted-foreground">
                {t('public.checkout.thanks.marketingConsent')}
              </dt>
              <dd className="text-foreground">
                {grant.marketingConsent
                  ? t('public.checkout.thanks.marketingYes')
                  : t('public.checkout.thanks.marketingNo')}
              </dd>
            </div>
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <dt className="text-muted-foreground">{t('public.checkout.thanks.createdAt')}</dt>
              <dd className="tabular-nums text-foreground">{formatDate(grant.createdAt)}</dd>
            </div>
          </dl>

          <div className="flex flex-wrap items-center gap-3 border-t border-border/70 bg-muted/20 px-6 py-4">
            <Link href="/checkout/public" className={outlineLinkClass}>
              <ArrowLeft className="size-4" aria-hidden="true" />
              <span>{t('public.checkout.thanks.backToCheckout')}</span>
            </Link>
            <Link href="/" className={primaryLinkClass}>
              {t('public.checkout.thanks.backHome')}
            </Link>
          </div>
        </section>
      </div>
    );
  }

  if (pix !== null) {
    return (
      <section
        aria-label={t('public.checkout.v2.pixCodeLabel')}
        className="mx-auto grid w-full max-w-xl overflow-hidden rounded-xl border border-border/80 bg-card"
      >
        <div className="grid gap-1.5 border-b border-border/70 bg-muted/35 px-6 py-5">
          <div className="flex items-center gap-2.5">
            <QrCode className="size-5 shrink-0 text-primary" aria-hidden="true" />
            <h2 className="text-xl font-semibold tracking-tight text-foreground">
              {t('public.checkout.v2.pixCodeLabel')}
            </h2>
          </div>
          <p className="text-sm text-muted-foreground">
            {t('public.checkout.v2.detailsHint')}
          </p>
        </div>

        <div className="grid gap-5 p-6">
          {pix.amountFormatted || pix.leadId ? (
            <dl className="grid gap-2.5 rounded-lg border border-border/70 bg-muted/30 px-4 py-3 text-sm">
              {pix.amountFormatted ? (
                <div className="flex flex-wrap items-baseline justify-between gap-2">
                  <dt className="text-muted-foreground">
                    {t('public.checkout.v2.pixAmountLabel')}
                  </dt>
                  <dd className="font-semibold tabular-nums text-foreground">
                    {pix.amountFormatted}
                  </dd>
                </div>
              ) : null}
              {pix.leadId ? (
                <div className="flex flex-wrap items-baseline justify-between gap-2">
                  <dt className="text-muted-foreground">{t('public.checkout.v2.pixRefLabel')}</dt>
                  <dd className="break-all font-mono text-xs text-foreground">{pix.leadId}</dd>
                </div>
              ) : null}
            </dl>
          ) : null}

          <div className="grid gap-2">
            <span className="text-xs font-medium text-muted-foreground">
              {t('public.checkout.v2.pixCodeLabel')}
            </span>
            <pre className="overflow-x-auto whitespace-pre-wrap break-all rounded-lg border border-border bg-muted/45 p-3.5 font-mono text-xs text-foreground">
              {pix.qrCode}
            </pre>
          </div>

          <div className="flex flex-wrap items-center gap-3">
            <Button
              type="button"
              variant="outline"
              className="min-h-11 sm:min-h-10"
              onClick={() => {
                void copyText(pix.qrCode, 'pix');
              }}
            >
              {pixCopied ? (
                <Check className="size-4 text-success" aria-hidden="true" />
              ) : (
                <Copy className="size-4" aria-hidden="true" />
              )}
              <span>
                {pixCopied
                  ? t('public.checkout.v2.receiptRefCopied')
                  : t('public.checkout.v2.copyReceiptRef')}
              </span>
            </Button>

            {pix.thanksUrl ? (
              <Link href={pix.thanksUrl} className={primaryLinkClass}>
                {t('public.checkout.thanks.title')}
              </Link>
            ) : null}
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-3 border-t border-border/70 bg-muted/20 px-6 py-4">
          <Button
            type="button"
            variant="ghost"
            className="min-h-11 sm:min-h-10"
            onClick={onBackToCheckout}
          >
            <ArrowLeft className="size-4" aria-hidden="true" />
            <span>{t('public.checkout.thanks.backToCheckout')}</span>
          </Button>
        </div>
      </section>
    );
  }

  return null;
}

export default CheckoutReceipt;

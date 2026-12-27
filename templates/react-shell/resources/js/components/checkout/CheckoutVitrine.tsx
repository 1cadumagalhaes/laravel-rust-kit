import { useState } from 'react';
import { Check, ChevronDown, Lock, ShieldCheck } from 'lucide-react';
import { Badge } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { cn } from '@/lib/utils';
import type { PlanPriceDto, PublicCheckoutPlanDto } from '@/types/billing';

export interface CheckoutVitrineProps {
  plan: PublicCheckoutPlanDto;
  price: PlanPriceDto;
  currency: string;
  effectiveAmountMinor: number | null;
  appName: string;
  pricingModeLabel: string;
  formattedZero: string;
  formattedTotal: string;
}

export function CheckoutVitrine({
  plan,
  price,
  currency,
  effectiveAmountMinor,
  appName,
  pricingModeLabel,
  formattedZero,
  formattedTotal,
}: CheckoutVitrineProps) {
  const { t } = useI18n();
  const [mobileExpanded, setMobileExpanded] = useState(false);

  const brandLetter = appName.trim().charAt(0);
  const brandInitial = brandLetter === '' ? 'A' : brandLetter.toUpperCase();
  const isFreeTotal = effectiveAmountMinor === 0;

  const displayTotal =
    effectiveAmountMinor === null
      ? '—'
      : isFreeTotal
        ? t('public.checkout.v2.freeTotalLabel', { amount: formattedZero })
        : formattedTotal;

  const previewHighlights = plan.features.slice(0, 3);
  const featureCountLabel =
    plan.features.length === 1
      ? t('public.checkout.v2.previewSingleFeature')
      : t('public.checkout.v2.previewFeaturesLabel', { count: plan.features.length });

  return (
    <>
      {/* Mobile compact expandable summary (<lg) so amount & e-mail sit above the fold at 375px */}
      <section
        aria-label={t('public.checkout.v2.summaryLabel')}
        className="rounded-xl border border-border/80 bg-muted/35 lg:hidden"
      >
        <button
          type="button"
          aria-expanded={mobileExpanded}
          aria-controls="checkout-mobile-vitrine-body"
          className="flex min-h-14 w-full items-center justify-between gap-3 rounded-xl px-4 py-3 text-start transition-[background-color,color] hover:bg-muted/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          onClick={() => setMobileExpanded((prev) => !prev)}
        >
          <span className="flex min-w-0 items-center gap-2.5">
            <span
              className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-xs font-semibold text-primary-foreground"
              aria-hidden="true"
            >
              {brandInitial}
            </span>
            <span className="grid min-w-0">
              <span className="truncate text-sm font-semibold text-foreground">{plan.name}</span>
              <span className="text-xs text-muted-foreground">
                {mobileExpanded
                  ? t('public.checkout.v2.summaryToggleHide')
                  : t('public.checkout.v2.summaryToggleShow')}
              </span>
            </span>
          </span>

          <span className="flex shrink-0 items-center gap-2">
            <span className="text-sm font-semibold tabular-nums text-foreground">
              {displayTotal}
            </span>
            <ChevronDown
              className={cn(
                'size-4 text-muted-foreground transition-transform duration-150',
                mobileExpanded && 'rotate-180',
              )}
              aria-hidden="true"
            />
          </span>
        </button>

        {mobileExpanded ? (
          <div
            id="checkout-mobile-vitrine-body"
            className="grid gap-5 border-t border-border/70 px-4 py-4"
          >
            {plan.description ? (
              <p className="text-sm text-muted-foreground">{plan.description}</p>
            ) : null}

            {plan.features.length > 0 ? (
              <div className="grid gap-2">
                <h3 className="text-xs font-semibold text-foreground">
                  {t('public.checkout.v2.includedHeading')}
                </h3>
                <ul className="grid gap-1.5 text-sm text-muted-foreground">
                  {plan.features.map((feature) => (
                    <li key={feature} className="flex items-start gap-2">
                      <Check className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
                      <span>{feature}</span>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}

            <dl className="grid gap-2 border-t border-border/70 pt-3 text-sm">
              <div className="flex items-baseline justify-between gap-2">
                <dt className="text-muted-foreground">{t('public.checkout.v2.receiptPlan')}</dt>
                <dd className="font-medium text-foreground">{plan.name}</dd>
              </div>
              <div className="flex items-baseline justify-between gap-2">
                <dt className="text-muted-foreground">{t('public.checkout.v2.receiptMode')}</dt>
                <dd className="text-foreground">{pricingModeLabel}</dd>
              </div>
              <div className="flex items-baseline justify-between gap-2">
                <dt className="text-muted-foreground">
                  {t('public.checkout.v2.receiptCurrency')}
                </dt>
                <dd className="font-mono text-xs uppercase text-foreground">{currency}</dd>
              </div>
            </dl>

            <div className="flex flex-wrap items-center gap-x-4 gap-y-1.5 border-t border-border/70 pt-3 text-xs text-muted-foreground">
              <span className="inline-flex items-center gap-1.5">
                <ShieldCheck className="size-3.5 shrink-0 text-success" aria-hidden="true" />
                <span>{t('public.checkout.v2.trustNoCard', { amount: formattedZero })}</span>
              </span>
              <span className="inline-flex items-center gap-1.5">
                <Lock className="size-3.5 shrink-0" aria-hidden="true" />
                <span>{t('public.checkout.v2.trustInstant')}</span>
              </span>
            </div>
          </div>
        ) : null}
      </section>

      {/* Desktop flat vitrine (lg+) */}
      <aside
        aria-label={t('public.checkout.v2.summaryLabel')}
        className="hidden h-full flex-col justify-between gap-6 rounded-xl border border-border/80 bg-muted/35 p-6 lg:flex"
      >
        <div className="grid gap-6">
          {/* Miniature workspace UI fragment built purely with semantic tokens */}
          <div
            data-ui
            className="grid gap-3 rounded-lg border border-border/80 bg-card p-4"
            aria-hidden="true"
          >
            <div className="flex items-center justify-between gap-2">
              <div className="flex min-w-0 items-center gap-2.5">
                <span className="flex size-7 shrink-0 items-center justify-center rounded-md bg-primary text-xs font-semibold text-primary-foreground">
                  {brandInitial}
                </span>
                <div className="grid min-w-0">
                  <span className="truncate text-xs font-semibold text-foreground">{appName}</span>
                  <span className="truncate text-[11px] text-muted-foreground">
                    {t('public.checkout.v2.previewLabel')}
                  </span>
                </div>
              </div>

              <span className="inline-flex shrink-0 items-center gap-1.5 rounded-md border border-success/30 bg-success/10 px-2 py-0.5 text-[11px] font-medium text-success">
                <span className="size-1.5 rounded-full bg-success" />
                <span>{t('public.checkout.v2.previewStatusActive')}</span>
              </span>
            </div>

            <div className="grid grid-cols-3 gap-2">
              <div className="grid gap-0.5 rounded-md border border-border/60 bg-muted/40 px-2.5 py-2">
                <span className="text-[11px] text-muted-foreground">
                  {t('public.checkout.v2.previewAccessLabel')}
                </span>
                <span className="truncate text-xs font-semibold text-foreground">
                  {t('public.checkout.v2.previewAccessInstant')}
                </span>
              </div>
              <div className="grid gap-0.5 rounded-md border border-border/60 bg-muted/40 px-2.5 py-2">
                <span className="text-[11px] text-muted-foreground">
                  {t('public.checkout.v2.previewCurrencyLabel')}
                </span>
                <span className="text-xs font-semibold tabular-nums text-foreground">
                  {currency}
                </span>
              </div>
              <div className="grid gap-0.5 rounded-md border border-border/60 bg-muted/40 px-2.5 py-2">
                <span className="text-[11px] text-muted-foreground">
                  {t('public.checkout.v2.receiptTotal')}
                </span>
                <span className="truncate text-xs font-semibold tabular-nums text-foreground">
                  {isFreeTotal ? t('public.checkout.v2.receiptFreeTag') : formattedTotal}
                </span>
              </div>
            </div>

            {previewHighlights.length > 0 ? (
              <div className="grid gap-1.5 border-t border-border/60 pt-2.5">
                {previewHighlights.map((item) => (
                  <div
                    key={item}
                    className="flex items-center justify-between gap-2 rounded-md bg-muted/35 px-2.5 py-1.5 text-xs text-foreground"
                  >
                    <span className="flex min-w-0 items-center gap-2">
                      <Check className="size-3.5 shrink-0 text-success" />
                      <span className="truncate">{item}</span>
                    </span>
                  </div>
                ))}
              </div>
            ) : (
              <p className="border-t border-border/60 pt-2.5 text-xs text-muted-foreground">
                {t('public.checkout.v2.noFeaturesFallback')}
              </p>
            )}
          </div>

          {/* Plan heading & description */}
          <div className="grid gap-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="text-xl font-semibold tracking-tight text-foreground">{plan.name}</h2>
              <Badge variant={price.pricingMode === 'pay_what_you_want' ? 'info' : 'secondary'}>
                {pricingModeLabel}
              </Badge>
            </div>
            {plan.description ? (
              <p className="text-sm leading-relaxed text-muted-foreground">{plan.description}</p>
            ) : null}
          </div>

          {/* Full feature checklist */}
          {plan.features.length > 0 ? (
            <div className="grid gap-2.5">
              <div className="flex items-baseline justify-between gap-2">
                <h3 className="text-sm font-medium text-foreground">
                  {t('public.checkout.v2.includedHeading')}
                </h3>
                <span className="text-xs tabular-nums text-muted-foreground">
                  {featureCountLabel}
                </span>
              </div>
              <ul className="grid gap-2 text-sm text-foreground/90">
                {plan.features.map((feature) => (
                  <li key={feature} className="flex items-start gap-2.5">
                    <Check className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
                    <span>{feature}</span>
                  </li>
                ))}
              </ul>
            </div>
          ) : null}
        </div>

        {/* Live dynamic order receipt footer & trust strip */}
        <div className="grid gap-4 border-t border-border/80 pt-5">
          <dl className="grid gap-2.5 text-sm">
            <div className="flex items-baseline justify-between gap-2">
              <dt className="text-muted-foreground">{t('public.checkout.v2.receiptPlan')}</dt>
              <dd className="font-medium text-foreground">{plan.name}</dd>
            </div>
            <div className="flex items-baseline justify-between gap-2">
              <dt className="text-muted-foreground">{t('public.checkout.v2.receiptMode')}</dt>
              <dd className="text-foreground">{pricingModeLabel}</dd>
            </div>
            <div className="flex items-baseline justify-between gap-2">
              <dt className="text-muted-foreground">{t('public.checkout.v2.receiptCurrency')}</dt>
              <dd className="font-mono text-xs uppercase text-foreground">{currency}</dd>
            </div>
            <div className="flex items-baseline justify-between gap-2 border-t border-border/70 pt-3">
              <dt className="font-medium text-foreground">
                {t('public.checkout.v2.receiptTotal')}
              </dt>
              <dd className="text-lg font-semibold tabular-nums text-foreground">
                {displayTotal}
              </dd>
            </div>
          </dl>

          <div className="grid gap-2 rounded-lg border border-border/70 bg-card/70 px-3.5 py-3 text-xs text-muted-foreground">
            <div className="flex items-center gap-2">
              <ShieldCheck className="size-4 shrink-0 text-success" aria-hidden="true" />
              <span>{t('public.checkout.v2.trustNoCard', { amount: formattedZero })}</span>
            </div>
            <div className="flex items-center gap-2">
              <Lock className="size-4 shrink-0" aria-hidden="true" />
              <span>
                {t('public.checkout.v2.trustInstant')} ·{' '}
                {t('public.checkout.v2.trustNoHiddenFees')}
              </span>
            </div>
          </div>
        </div>
      </aside>
    </>
  );
}

export default CheckoutVitrine;

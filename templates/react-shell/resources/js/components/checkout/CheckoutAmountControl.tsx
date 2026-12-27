import { CircleAlert } from 'lucide-react';
import { Badge, Label, Select, type SelectOption } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { cn } from '@/lib/utils';
import type { PlanPriceDto } from '@/types/billing';

export interface CheckoutAmountControlProps {
  value: string;
  onChange: (value: string) => void;
  prices: PlanPriceDto[];
  selectedPriceId: string;
  onSelectPriceId: (id: string) => void;
  priceOptions: SelectOption[];
  isPwyw: boolean;
  activeCurrency: string;
  currencySymbol: string;
  fixedAmountFormatted: string;
  pricingModeLabel: string;
  presets: number[];
  parsedPwywMinor: number | null;
  amountHint: string;
  amountError: string | null;
  amountDescribedBy: string;
  formatPricePill: (price: PlanPriceDto) => string;
  formatPriceMeta: (price: PlanPriceDto) => string;
  formatPresetLabel: (minorUnits: number) => string;
  onSelectPreset: (minorUnits: number) => void;
  onBlurAmount: () => void;
}

export function CheckoutAmountControl({
  value,
  onChange,
  prices,
  selectedPriceId,
  onSelectPriceId,
  priceOptions,
  isPwyw,
  activeCurrency,
  currencySymbol,
  fixedAmountFormatted,
  pricingModeLabel,
  presets,
  parsedPwywMinor,
  amountHint,
  amountError,
  amountDescribedBy,
  formatPricePill,
  formatPriceMeta,
  formatPresetLabel,
  onSelectPreset,
  onBlurAmount,
}: CheckoutAmountControlProps) {
  const { t } = useI18n();

  return (
    <div className="grid gap-5">
      {/* Price option selector: segmented toggle pills for <=5 active prices, <select> fallback for >5 */}
      {prices.length > 1 ? (
        <div className="grid gap-2">
          {prices.length <= 5 ? (
            <>
              <span className="text-sm font-medium leading-none text-foreground">
                {t('public.checkout.v2.priceOptionGroupLabel')}
              </span>
              <div
                role="group"
                aria-label={t('public.checkout.v2.priceOptionGroupLabel')}
                className="flex flex-wrap gap-2"
              >
                {prices.map((price) => {
                  const selected = selectedPriceId === price.id;
                  return (
                    <button
                      key={price.id}
                      type="button"
                      aria-pressed={selected}
                      className={cn(
                        'inline-flex min-h-11 items-center gap-2 rounded-lg border px-3.5 py-2 text-start text-sm font-medium transition-[border-color,background-color,color] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10',
                        selected
                          ? 'border-primary bg-primary text-primary-foreground'
                          : 'border-border bg-background text-foreground hover:border-primary/50 hover:bg-muted/50',
                      )}
                      onClick={() => onSelectPriceId(price.id)}
                    >
                      <span className="tabular-nums">{formatPricePill(price)}</span>
                      <span
                        className={cn(
                          'text-xs font-normal',
                          selected ? 'text-primary-foreground/85' : 'text-muted-foreground',
                        )}
                      >
                        {formatPriceMeta(price)}
                      </span>
                    </button>
                  );
                })}
              </div>
            </>
          ) : (
            <>
              <Label htmlFor="public-checkout-price">
                {t('public.checkout.v2.priceOptionGroupLabel')}
              </Label>
              <Select
                id="public-checkout-price"
                value={selectedPriceId}
                options={priceOptions}
                onValueChange={(next) => {
                  if (next) {
                    onSelectPriceId(next);
                  }
                }}
              />
            </>
          )}
        </div>
      ) : null}

      {/* Hero PWYW Amount Control */}
      {isPwyw ? (
        <div className="grid gap-3">
          <div className="grid gap-2">
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <Label htmlFor="public-checkout-amount" className="text-sm font-medium text-foreground">
                {t('public.checkout.v2.customAmountLabel')}
              </Label>
              <span className="font-mono text-xs uppercase text-muted-foreground">
                {activeCurrency}
              </span>
            </div>

            <div className="flex min-h-14 items-center gap-3 rounded-lg border border-input bg-background px-4 transition-[border-color,box-shadow] focus-within:border-ring focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background has-[input[aria-invalid=true]]:border-destructive">
              <span
                className="shrink-0 select-none text-lg font-medium text-muted-foreground"
                aria-hidden="true"
              >
                {currencySymbol}
              </span>
              <input
                id="public-checkout-amount"
                value={value}
                type="text"
                inputMode="decimal"
                autoComplete="off"
                className="h-full min-h-12 w-full min-w-0 border-0 bg-transparent p-0 text-2xl font-semibold tracking-tight tabular-nums text-foreground placeholder:text-muted-foreground focus:outline-none focus-visible:outline-none"
                aria-invalid={amountError ? 'true' : undefined}
                aria-describedby={amountDescribedBy}
                onChange={(event) => onChange(event.target.value)}
                onBlur={onBlurAmount}
              />
            </div>

            {amountError ? (
              <p
                id="public-checkout-amount-error"
                role="alert"
                className="flex items-center gap-1.5 text-sm font-medium text-destructive"
              >
                <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
                <span>{amountError}</span>
              </p>
            ) : null}
            <p id="public-checkout-amount-hint" className="text-xs text-muted-foreground">
              {amountHint}
            </p>
          </div>

          {/* 1-click preset pills (Free treated as an equal first-class option) */}
          {presets.length > 0 ? (
            <div
              role="group"
              aria-label={t('public.checkout.presetsLabel')}
              className="flex flex-wrap gap-2"
            >
              {presets.map((preset) => {
                const selected = parsedPwywMinor === preset;
                return (
                  <button
                    key={preset}
                    type="button"
                    aria-pressed={selected}
                    className={cn(
                      'inline-flex min-h-11 items-center justify-center rounded-lg border px-3.5 text-sm font-medium tabular-nums transition-[border-color,background-color,color] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10',
                      selected
                        ? 'border-primary bg-primary text-primary-foreground'
                        : 'border-border bg-background text-foreground hover:border-primary/50 hover:bg-muted/50',
                    )}
                    onClick={() => onSelectPreset(preset)}
                  >
                    {formatPresetLabel(preset)}
                  </button>
                );
              })}
            </div>
          ) : null}
        </div>
      ) : (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border/80 bg-muted/35 px-4 py-3.5">
          <div className="grid gap-1">
            <span className="text-xs font-medium text-muted-foreground">
              {t('public.checkout.v2.fixedPriceLabel')}
            </span>
            <span className="text-2xl font-semibold tracking-tight tabular-nums text-foreground">
              {fixedAmountFormatted}
            </span>
          </div>
          <Badge variant="secondary">{pricingModeLabel}</Badge>
        </div>
      )}
    </div>
  );
}

export default CheckoutAmountControl;

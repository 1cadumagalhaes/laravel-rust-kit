<script lang="ts">
  import { CircleAlert } from '@lucide/svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Select from '@/components/ui/Select.svelte';
  import type { SelectOption } from '@/components/ui/types';
  import { useI18n } from '@/lib/i18n.svelte';
  import { cn } from '@/lib/utils';
  import type { PlanPriceDto } from '@/types/billing';

  interface Props {
    amountInput?: string;
    prices: PlanPriceDto[];
    selectedPriceId: string;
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
    onSelectPriceId: (priceId: string) => void;
    onSelectPreset: (minorUnits: number) => void;
    onBlurAmount: () => void;
  }

  let {
    amountInput = $bindable(''),
    prices,
    selectedPriceId,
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
    onSelectPriceId,
    onSelectPreset,
    onBlurAmount,
  }: Props = $props();

  const i18n = useI18n();
  const t = i18n.t;
</script>

<div class="grid gap-5">
  <!-- Price option selector: segmented toggle pills for <=5 active prices, <select> fallback for >5 -->
  {#if prices.length > 1}
    <div class="grid gap-2">
      {#if prices.length <= 5}
        <span class="text-sm font-medium leading-none text-foreground">
          {t('public.checkout.amountLabel')}
        </span>
        <div
          role="group"
          aria-label={t('public.checkout.v2.priceOptionGroupLabel')}
          class="flex flex-wrap gap-2"
        >
          {#each prices as price (price.id)}
            {const isSelected = $derived(selectedPriceId === price.id)}
            <button
              type="button"
              aria-pressed={isSelected}
              class={cn(
                'inline-flex min-h-11 items-center gap-2 rounded-lg border px-3.5 py-2 text-start text-sm font-medium transition-[border-color,background-color,color] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10',
                isSelected
                  ? 'border-primary bg-primary text-primary-foreground'
                  : 'border-border bg-background text-foreground hover:border-primary/50 hover:bg-muted/50',
              )}
              onclick={() => onSelectPriceId(price.id)}
            >
              <span class="tabular-nums">{formatPricePill(price)}</span>
              <span
                class={cn(
                  'text-xs font-normal',
                  isSelected ? 'text-primary-foreground/85' : 'text-muted-foreground',
                )}
              >
                {formatPriceMeta(price)}
              </span>
            </button>
          {/each}
        </div>
      {:else}
        <Label for="public-checkout-price">{t('public.checkout.amountLabel')}</Label>
        <Select
          id="public-checkout-price"
          value={selectedPriceId}
          options={priceOptions}
          onValueChange={(value) => {
            if (value !== undefined) {
              onSelectPriceId(value);
            }
          }}
        />
      {/if}
    </div>
  {/if}

  <!-- Hero PWYW Amount Control -->
  {#if isPwyw}
    <div class="grid gap-3">
      <div class="grid gap-2">
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <Label for="public-checkout-amount" class="text-sm font-medium text-foreground">
            {t('public.checkout.v2.customAmountLabel')}
          </Label>
          <span class="font-mono text-xs uppercase text-muted-foreground">
            {activeCurrency}
          </span>
        </div>

        <div
          class="flex min-h-14 items-center gap-3 rounded-lg border border-input bg-background px-4 transition-[border-color,box-shadow] focus-within:border-ring focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background has-[input[aria-invalid=true]]:border-destructive"
        >
          <span
            class="shrink-0 select-none text-lg font-medium text-muted-foreground"
            aria-hidden="true"
          >
            {currencySymbol}
          </span>
          <input
            id="public-checkout-amount"
            bind:value={amountInput}
            type="text"
            inputmode="decimal"
            autocomplete="off"
            class="h-full min-h-12 w-full min-w-0 border-0 bg-transparent p-0 text-2xl font-semibold tracking-tight tabular-nums text-foreground placeholder:text-muted-foreground focus:outline-none focus-visible:outline-none"
            aria-invalid={amountError ? 'true' : undefined}
            aria-describedby={amountDescribedBy}
            onblur={onBlurAmount}
          />
        </div>

        {#if amountError}
          <p
            id="public-checkout-amount-error"
            role="alert"
            class="flex items-center gap-1.5 text-sm font-medium text-destructive"
          >
            <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
            <span>{amountError}</span>
          </p>
        {/if}
        <p id="public-checkout-amount-hint" class="text-xs text-muted-foreground">
          {amountHint}
        </p>
      </div>

      <!-- 1-click preset pills (Free treated as an equal first-class option) -->
      {#if presets.length > 0}
        <div
          role="group"
          aria-label={t('public.checkout.presetGroupLabel')}
          class="flex flex-wrap gap-2"
        >
          {#each presets as preset (preset)}
            {const isSelected = $derived(parsedPwywMinor === preset)}
            <button
              type="button"
              aria-pressed={isSelected}
              class={cn(
                'inline-flex min-h-11 items-center justify-center rounded-lg border px-3.5 text-sm font-medium tabular-nums transition-[border-color,background-color,color] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10',
                isSelected
                  ? 'border-primary bg-primary text-primary-foreground'
                  : 'border-border bg-background text-foreground hover:border-primary/50 hover:bg-muted/50',
              )}
              onclick={() => onSelectPreset(preset)}
            >
              {formatPresetLabel(preset)}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {:else}
    <!-- Fixed price summary -->
    <div
      class="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border/80 bg-muted/35 px-4 py-3.5"
    >
      <div class="grid gap-1">
        <span class="text-xs font-medium text-muted-foreground">
          {t('public.checkout.v2.fixedPriceLabel')}
        </span>
        <span class="text-2xl font-semibold tracking-tight tabular-nums text-foreground">
          {fixedAmountFormatted}
        </span>
      </div>
      <Badge variant="secondary">{pricingModeLabel}</Badge>
    </div>
  {/if}
</div>

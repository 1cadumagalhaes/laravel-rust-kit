<script setup lang="ts">
import { CircleAlert } from 'lucide-vue-next';
import Badge from '@/components/ui/Badge.vue';
import Label from '@/components/ui/Label.vue';
import Select from '@/components/ui/Select.vue';
import type { SelectOption } from '@/components/ui';
import { useI18n } from '@/composables/useI18n';
import { cn } from '@/lib/utils';
import type { PlanPriceDto } from '@/types/billing';

const props = defineProps<{
  modelValue: string;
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
}>();

const emit = defineEmits<{
  (event: 'update:modelValue', value: string): void;
  (event: 'update:selectedPriceId', value: string): void;
  (event: 'selectPreset', minorUnits: number): void;
  (event: 'blurAmount'): void;
}>();

const { t } = useI18n();

function onAmountInput(event: Event): void {
  const target = event.target;
  if (target instanceof HTMLInputElement) {
    emit('update:modelValue', target.value);
  }
}

function onPriceSelectUpdate(value: string | undefined): void {
  if (value !== undefined) {
    emit('update:selectedPriceId', value);
  }
}
</script>

<template>
  <div class="grid gap-5">
    <!-- Price option selector: segmented toggle pills for <=5 active prices, <select> fallback for >5 -->
    <div v-if="props.prices.length > 1" class="grid gap-2">
      <span
        v-if="props.prices.length <= 5"
        class="text-sm font-medium leading-none text-foreground"
      >
        {{ t('public.checkout.priceOptionLabel') }}
      </span>
      <div
        v-if="props.prices.length <= 5"
        role="group"
        :aria-label="t('public.checkout.v2.priceOptionGroupLabel')"
        class="flex flex-wrap gap-2"
      >
        <button
          v-for="price in props.prices"
          :key="price.id"
          type="button"
          :aria-pressed="props.selectedPriceId === price.id"
          :class="
            cn(
              'inline-flex min-h-11 items-center gap-2 rounded-lg border px-3.5 py-2 text-start text-sm font-medium transition-[border-color,background-color,color] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10',
              props.selectedPriceId === price.id
                ? 'border-primary bg-primary text-primary-foreground'
                : 'border-border bg-background text-foreground hover:border-primary/50 hover:bg-muted/50',
            )
          "
          @click="emit('update:selectedPriceId', price.id)"
        >
          <span class="tabular-nums">{{ props.formatPricePill(price) }}</span>
          <span
            :class="
              cn(
                'text-xs font-normal',
                props.selectedPriceId === price.id
                  ? 'text-primary-foreground/85'
                  : 'text-muted-foreground',
              )
            "
          >
            {{ props.formatPriceMeta(price) }}
          </span>
        </button>
      </div>

      <template v-else>
        <Label for="public-checkout-price">{{ t('public.checkout.priceOptionLabel') }}</Label>
        <Select
          id="public-checkout-price"
          :model-value="props.selectedPriceId"
          :options="props.priceOptions"
          @update:model-value="onPriceSelectUpdate"
        />
      </template>
    </div>

    <!-- Hero PWYW Amount Control -->
    <div v-if="props.isPwyw" class="grid gap-3">
      <div class="grid gap-2">
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <Label for="public-checkout-amount" class="text-sm font-medium text-foreground">
            {{ t('public.checkout.v2.customAmountLabel') }}
          </Label>
          <span class="font-mono text-xs uppercase text-muted-foreground">
            {{ props.activeCurrency }}
          </span>
        </div>

        <div
          class="flex min-h-14 items-center gap-3 rounded-lg border border-input bg-background px-4 transition-[border-color,box-shadow] focus-within:border-ring focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background has-[input[aria-invalid=true]]:border-destructive"
        >
          <span
            class="shrink-0 select-none text-lg font-medium text-muted-foreground"
            aria-hidden="true"
          >
            {{ props.currencySymbol }}
          </span>
          <input
            id="public-checkout-amount"
            :value="props.modelValue"
            type="text"
            inputmode="decimal"
            autocomplete="off"
            class="h-full min-h-12 w-full min-w-0 border-0 bg-transparent p-0 text-2xl font-semibold tracking-tight tabular-nums text-foreground placeholder:text-muted-foreground focus:outline-none focus-visible:outline-none"
            :aria-invalid="props.amountError ? 'true' : undefined"
            :aria-describedby="props.amountDescribedBy"
            @input="onAmountInput"
            @blur="emit('blurAmount')"
          />
        </div>

        <p
          v-if="props.amountError"
          id="public-checkout-amount-error"
          role="alert"
          class="flex items-center gap-1.5 text-sm font-medium text-destructive"
        >
          <CircleAlert class="size-4 shrink-0" aria-hidden="true" />
          <span>{{ props.amountError }}</span>
        </p>
        <p id="public-checkout-amount-hint" class="text-xs text-muted-foreground">
          {{ props.amountHint }}
        </p>
      </div>

      <!-- 1-click preset pills (Free treated as an equal first-class option) -->
      <div
        v-if="props.presets.length > 0"
        role="group"
        :aria-label="t('public.checkout.presetGroupLabel')"
        class="flex flex-wrap gap-2"
      >
        <button
          v-for="preset in props.presets"
          :key="preset"
          type="button"
          :aria-pressed="props.parsedPwywMinor === preset"
          :class="
            cn(
              'inline-flex min-h-11 items-center justify-center rounded-lg border px-3.5 text-sm font-medium tabular-nums transition-[border-color,background-color,color] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10',
              props.parsedPwywMinor === preset
                ? 'border-primary bg-primary text-primary-foreground'
                : 'border-border bg-background text-foreground hover:border-primary/50 hover:bg-muted/50',
            )
          "
          @click="emit('selectPreset', preset)"
        >
          {{ props.formatPresetLabel(preset) }}
        </button>
      </div>
    </div>

    <!-- Fixed price summary -->
    <div
      v-else
      class="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border/80 bg-muted/35 px-4 py-3.5"
    >
      <div class="grid gap-1">
        <span class="text-xs font-medium text-muted-foreground">
          {{ t('public.checkout.v2.fixedPriceLabel') }}
        </span>
        <span class="text-2xl font-semibold tracking-tight tabular-nums text-foreground">
          {{ props.fixedAmountFormatted }}
        </span>
      </div>
      <Badge variant="secondary">{{ props.pricingModeLabel }}</Badge>
    </div>
  </div>
</template>

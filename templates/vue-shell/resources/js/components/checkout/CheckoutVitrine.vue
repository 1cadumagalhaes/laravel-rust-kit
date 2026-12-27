<script setup lang="ts">
import { computed, ref } from 'vue';
import { Check, ChevronDown, Lock, ShieldCheck } from 'lucide-vue-next';
import Badge from '@/components/ui/Badge.vue';
import { useI18n } from '@/composables/useI18n';
import { cn } from '@/lib/utils';
import type { PlanPriceDto, PublicCheckoutPlanDto } from '@/types/billing';

const props = defineProps<{
  plan: PublicCheckoutPlanDto;
  price: PlanPriceDto;
  currency: string;
  effectiveAmountMinor: number | null;
  appName: string;
  pricingModeLabel: string;
  formattedZero: string;
  formattedTotal: string;
}>();

const { t } = useI18n();
const mobileExpanded = ref(false);

const brandInitial = computed(() => {
  const letter = props.appName.trim().charAt(0);
  return letter === '' ? 'A' : letter.toUpperCase();
});

const isFreeTotal = computed(() => props.effectiveAmountMinor === 0);

const displayTotal = computed(() => {
  if (props.effectiveAmountMinor === null) {
    return '—';
  }
  if (isFreeTotal.value) {
    return t('public.checkout.v2.freeTotalLabel', { amount: props.formattedZero });
  }
  return props.formattedTotal;
});

const previewHighlights = computed(() => props.plan.features.slice(0, 3));

const featureCountLabel = computed(() => {
  const count = props.plan.features.length;
  if (count === 1) {
    return t('public.checkout.v2.previewSingleFeature');
  }
  return t('public.checkout.v2.previewFeaturesLabel', { count });
});
</script>

<template>
  <!-- Mobile compact expandable summary (<lg) so amount & e-mail sit above the fold at 375px -->
  <section
    :aria-label="t('public.checkout.v2.summaryLabel')"
    class="rounded-xl border border-border/80 bg-muted/35 lg:hidden"
  >
    <button
      type="button"
      :aria-expanded="mobileExpanded"
      aria-controls="checkout-mobile-vitrine-body"
      class="flex min-h-14 w-full items-center justify-between gap-3 rounded-xl px-4 py-3 text-start transition-[background-color,color] hover:bg-muted/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      @click="mobileExpanded = !mobileExpanded"
    >
      <span class="flex min-w-0 items-center gap-2.5">
        <span
          class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-xs font-semibold text-primary-foreground"
          aria-hidden="true"
        >
          {{ brandInitial }}
        </span>
        <span class="grid min-w-0">
          <span class="truncate text-sm font-semibold text-foreground">
            {{ props.plan.name }}
          </span>
          <span class="text-xs text-muted-foreground">
            {{
              mobileExpanded
                ? t('public.checkout.v2.summaryToggleHide')
                : t('public.checkout.v2.summaryToggleShow')
            }}
          </span>
        </span>
      </span>

      <span class="flex shrink-0 items-center gap-2">
        <span class="text-sm font-semibold tabular-nums text-foreground">
          {{ displayTotal }}
        </span>
        <ChevronDown
          :class="
            cn(
              'size-4 text-muted-foreground transition-transform duration-150',
              mobileExpanded && 'rotate-180',
            )
          "
          aria-hidden="true"
        />
      </span>
    </button>

    <div
      v-show="mobileExpanded"
      id="checkout-mobile-vitrine-body"
      class="grid gap-5 border-t border-border/70 px-4 py-4"
    >
      <p v-if="props.plan.description" class="text-sm text-muted-foreground">
        {{ props.plan.description }}
      </p>

      <div v-if="props.plan.features.length > 0" class="grid gap-2">
        <h3 class="text-xs font-semibold text-foreground">
          {{ t('public.checkout.v2.includedHeading') }}
        </h3>
        <ul class="grid gap-1.5 text-sm text-muted-foreground">
          <li
            v-for="feature in props.plan.features"
            :key="feature"
            class="flex items-start gap-2"
          >
            <Check class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
            <span>{{ feature }}</span>
          </li>
        </ul>
      </div>

      <dl class="grid gap-2 border-t border-border/70 pt-3 text-sm">
        <div class="flex items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{{ t('public.checkout.v2.receiptPlan') }}</dt>
          <dd class="font-medium text-foreground">{{ props.plan.name }}</dd>
        </div>
        <div class="flex items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{{ t('public.checkout.v2.receiptMode') }}</dt>
          <dd class="text-foreground">{{ props.pricingModeLabel }}</dd>
        </div>
        <div class="flex items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{{ t('public.checkout.v2.receiptCurrency') }}</dt>
          <dd class="font-mono text-xs uppercase text-foreground">{{ props.currency }}</dd>
        </div>
      </dl>

      <div
        class="flex flex-wrap items-center gap-x-4 gap-y-1.5 border-t border-border/70 pt-3 text-xs text-muted-foreground"
      >
        <span class="inline-flex items-center gap-1.5">
          <ShieldCheck class="size-3.5 shrink-0 text-success" aria-hidden="true" />
          <span>{{ t('public.checkout.v2.trustNoCard', { amount: props.formattedZero }) }}</span>
        </span>
        <span class="inline-flex items-center gap-1.5">
          <Lock class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('public.checkout.v2.trustInstant') }}</span>
        </span>
      </div>
    </div>
  </section>

  <!-- Desktop flat vitrine (lg+) -->
  <aside
    :aria-label="t('public.checkout.v2.summaryLabel')"
    class="hidden h-full flex-col justify-between gap-6 rounded-xl border border-border/80 bg-muted/35 p-6 lg:flex"
  >
    <div class="grid gap-6">
      <!-- Miniature workspace UI fragment built purely with semantic tokens -->
      <div
        data-ui
        class="grid gap-3 rounded-lg border border-border/80 bg-card p-4"
        aria-hidden="true"
      >
        <div class="flex items-center justify-between gap-2">
          <div class="flex min-w-0 items-center gap-2.5">
            <span
              class="flex size-7 shrink-0 items-center justify-center rounded-md bg-primary text-xs font-semibold text-primary-foreground"
            >
              {{ brandInitial }}
            </span>
            <div class="grid min-w-0">
              <span class="truncate text-xs font-semibold text-foreground">
                {{ props.appName }}
              </span>
              <span class="truncate text-[11px] text-muted-foreground">
                {{ t('public.checkout.v2.previewLabel') }}
              </span>
            </div>
          </div>

          <span
            class="inline-flex shrink-0 items-center gap-1.5 rounded-md border border-success/30 bg-success/10 px-2 py-0.5 text-[11px] font-medium text-success"
          >
            <span class="size-1.5 rounded-full bg-success" />
            <span>{{ t('public.checkout.v2.previewStatusActive') }}</span>
          </span>
        </div>

        <div class="grid grid-cols-3 gap-2">
          <div class="grid gap-0.5 rounded-md border border-border/60 bg-muted/40 px-2.5 py-2">
            <span class="text-[11px] text-muted-foreground">
              {{ t('public.checkout.v2.previewAccessLabel') }}
            </span>
            <span class="truncate text-xs font-semibold text-foreground">
              {{ t('public.checkout.v2.previewAccessInstant') }}
            </span>
          </div>
          <div class="grid gap-0.5 rounded-md border border-border/60 bg-muted/40 px-2.5 py-2">
            <span class="text-[11px] text-muted-foreground">
              {{ t('public.checkout.v2.previewCurrencyLabel') }}
            </span>
            <span class="text-xs font-semibold tabular-nums text-foreground">
              {{ props.currency }}
            </span>
          </div>
          <div class="grid gap-0.5 rounded-md border border-border/60 bg-muted/40 px-2.5 py-2">
            <span class="text-[11px] text-muted-foreground">
              {{ t('public.checkout.v2.receiptTotal') }}
            </span>
            <span class="truncate text-xs font-semibold tabular-nums text-foreground">
              {{ isFreeTotal ? t('public.checkout.v2.receiptFreeTag') : props.formattedTotal }}
            </span>
          </div>
        </div>

        <div
          v-if="previewHighlights.length > 0"
          class="grid gap-1.5 border-t border-border/60 pt-2.5"
        >
          <div
            v-for="item in previewHighlights"
            :key="item"
            class="flex items-center justify-between gap-2 rounded-md bg-muted/35 px-2.5 py-1.5 text-xs text-foreground"
          >
            <span class="flex min-w-0 items-center gap-2">
              <Check class="size-3.5 shrink-0 text-success" />
              <span class="truncate">{{ item }}</span>
            </span>
          </div>
        </div>
        <p
          v-else
          class="border-t border-border/60 pt-2.5 text-xs text-muted-foreground"
        >
          {{ t('public.checkout.v2.noFeaturesFallback') }}
        </p>
      </div>

      <!-- Plan heading & description -->
      <div class="grid gap-2">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h2 class="text-xl font-semibold tracking-tight text-foreground">
            {{ props.plan.name }}
          </h2>
          <Badge :variant="props.price.pricingMode === 'pay_what_you_want' ? 'info' : 'secondary'">
            {{ props.pricingModeLabel }}
          </Badge>
        </div>
        <p v-if="props.plan.description" class="text-sm leading-relaxed text-muted-foreground">
          {{ props.plan.description }}
        </p>
      </div>

      <!-- Full feature checklist -->
      <div v-if="props.plan.features.length > 0" class="grid gap-2.5">
        <div class="flex items-baseline justify-between gap-2">
          <h3 class="text-sm font-medium text-foreground">
            {{ t('public.checkout.v2.includedHeading') }}
          </h3>
          <span class="text-xs tabular-nums text-muted-foreground">
            {{ featureCountLabel }}
          </span>
        </div>
        <ul class="grid gap-2 text-sm text-foreground/90">
          <li
            v-for="feature in props.plan.features"
            :key="feature"
            class="flex items-start gap-2.5"
          >
            <Check class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
            <span>{{ feature }}</span>
          </li>
        </ul>
      </div>
    </div>

    <!-- Live dynamic order receipt footer & trust strip -->
    <div class="grid gap-4 border-t border-border/80 pt-5">
      <dl class="grid gap-2.5 text-sm">
        <div class="flex items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{{ t('public.checkout.v2.receiptPlan') }}</dt>
          <dd class="font-medium text-foreground">{{ props.plan.name }}</dd>
        </div>
        <div class="flex items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{{ t('public.checkout.v2.receiptMode') }}</dt>
          <dd class="text-foreground">{{ props.pricingModeLabel }}</dd>
        </div>
        <div class="flex items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{{ t('public.checkout.v2.receiptCurrency') }}</dt>
          <dd class="font-mono text-xs uppercase text-foreground">{{ props.currency }}</dd>
        </div>
        <div class="flex items-baseline justify-between gap-2 border-t border-border/70 pt-3">
          <dt class="font-medium text-foreground">{{ t('public.checkout.v2.receiptTotal') }}</dt>
          <dd class="text-lg font-semibold tabular-nums text-foreground">
            {{ displayTotal }}
          </dd>
        </div>
      </dl>

      <div class="grid gap-2 rounded-lg border border-border/70 bg-card/70 px-3.5 py-3 text-xs text-muted-foreground">
        <div class="flex items-center gap-2">
          <ShieldCheck class="size-4 shrink-0 text-success" aria-hidden="true" />
          <span>{{ t('public.checkout.v2.trustNoCard', { amount: props.formattedZero }) }}</span>
        </div>
        <div class="flex items-center gap-2">
          <Lock class="size-4 shrink-0" aria-hidden="true" />
          <span>
            {{ t('public.checkout.v2.trustInstant') }} ·
            {{ t('public.checkout.v2.trustNoHiddenFees') }}
          </span>
        </div>
      </div>
    </div>
  </aside>
</template>

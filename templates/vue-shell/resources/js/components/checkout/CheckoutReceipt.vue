<script setup lang="ts">
import { ref } from 'vue';
import { Link } from '@inertiajs/vue3';
import {
  ArrowLeft,
  Check,
  CheckCircle2,
  CircleAlert,
  Clock,
  Copy,
  QrCode,
} from 'lucide-vue-next';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Separator from '@/components/ui/Separator.vue';
import { useI18n } from '@/composables/useI18n';
import type { BillingProviderId, PublicLeadGrantDto } from '@/types/billing';

export interface PixReceiptOutcome {
  leadId: string;
  status: string;
  thanksUrl: string | null;
  qrCode: string;
  amountFormatted?: string;
}

const props = withDefaults(
  defineProps<{
    grant?: PublicLeadGrantDto | null;
    grantStatusMeta?: {
      variant: 'success' | 'warning' | 'destructive' | 'secondary';
      label: string;
      subtitle: string;
    } | null;
    pix?: PixReceiptOutcome | null;
    providerLabel: (id: BillingProviderId) => string;
  }>(),
  {
    grant: null,
    grantStatusMeta: null,
    pix: null,
  },
);

const emit = defineEmits<{
  (event: 'backToCheckout'): void;
}>();

const { t, formatMoney, formatDate } = useI18n();
const refCopied = ref(false);
const pixCopied = ref(false);

async function copyText(value: string, target: 'ref' | 'pix'): Promise<void> {
  if (!value) {
    return;
  }
  try {
    await navigator.clipboard.writeText(value);
    if (target === 'ref') {
      refCopied.value = true;
    } else {
      pixCopied.value = true;
    }
  } catch {
    if (target === 'ref') {
      refCopied.value = false;
    } else {
      pixCopied.value = false;
    }
  }
}

const primaryLinkClass =
  'inline-flex min-h-11 items-center justify-center gap-2 rounded-lg bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10';
const outlineLinkClass =
  'inline-flex min-h-11 items-center justify-center gap-2 rounded-lg border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10';
</script>

<template>
  <!-- State A: Thank-you / Grant receipt -->
  <div v-if="props.grant !== null && props.grantStatusMeta !== null" class="mx-auto grid w-full max-w-2xl gap-6">
    <div class="grid gap-2">
      <div class="flex flex-wrap items-center gap-3">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground sm:text-3xl">
          {{ t('public.checkout.thanks.title') }}
        </h1>
        <Badge :variant="props.grantStatusMeta.variant">
          <CheckCircle2
            v-if="props.grant.status === 'granted' || props.grant.status === 'paid'"
            class="size-3.5"
            aria-hidden="true"
          />
          <Clock
            v-else-if="props.grant.status === 'pending'"
            class="size-3.5"
            aria-hidden="true"
          />
          <CircleAlert
            v-else-if="props.grant.status === 'failed'"
            class="size-3.5"
            aria-hidden="true"
          />
          <span>{{ props.grantStatusMeta.label }}</span>
        </Badge>
      </div>
      <p class="text-sm text-muted-foreground sm:text-base">
        {{ props.grantStatusMeta.subtitle }}
      </p>
    </div>

    <section
      :aria-label="t('public.checkout.v2.receiptMeta')"
      class="overflow-hidden rounded-xl border border-border/80 bg-card"
    >
      <div class="flex flex-wrap items-center justify-between gap-3 border-b border-border/70 bg-muted/35 px-6 py-4">
        <div class="grid gap-0.5">
          <span class="text-xs text-muted-foreground">
            {{ t('public.checkout.thanks.amount') }}
          </span>
          <span class="text-2xl font-semibold tracking-tight tabular-nums text-foreground">
            {{
              formatMoney({
                minorUnits: props.grant.amountMinor,
                currency: props.grant.currency,
              })
            }}
          </span>
        </div>

        <Button
          type="button"
          variant="outline"
          class="min-h-11 sm:min-h-10"
          @click="copyText(props.grant.leadId, 'ref')"
        >
          <Check v-if="refCopied" class="size-4 text-success" aria-hidden="true" />
          <Copy v-else class="size-4" aria-hidden="true" />
          <span>
            {{
              refCopied
                ? t('public.checkout.v2.receiptRefCopied')
                : t('public.checkout.v2.copyReceiptRef')
            }}
          </span>
        </Button>
      </div>

      <dl class="grid gap-3.5 p-6 text-sm">
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{{ t('public.checkout.thanks.leadId') }}</dt>
          <dd class="font-mono text-xs text-foreground break-all">
            {{ props.grant.leadId }}
          </dd>
        </div>
        <Separator />
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{{ t('public.checkout.thanks.email') }}</dt>
          <dd class="font-medium text-foreground break-all">{{ props.grant.email }}</dd>
        </div>
        <div
          v-if="props.grant.name"
          class="flex flex-wrap items-baseline justify-between gap-2"
        >
          <dt class="text-muted-foreground">{{ t('public.checkout.thanks.name') }}</dt>
          <dd class="font-medium text-foreground">{{ props.grant.name }}</dd>
        </div>
        <Separator />
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{{ t('public.checkout.thanks.plan') }}</dt>
          <dd class="font-medium text-foreground">{{ props.grant.planCode }}</dd>
        </div>
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">
            {{ t('public.checkout.thanks.pricingMode') }}
          </dt>
          <dd>
            <Badge variant="secondary">
              {{
                props.grant.pricingMode === 'pay_what_you_want'
                  ? t('public.checkout.pwywBadge')
                  : t('public.checkout.oneTimeBadge')
              }}
            </Badge>
          </dd>
        </div>
        <div
          v-if="props.grant.provider"
          class="flex flex-wrap items-baseline justify-between gap-2"
        >
          <dt class="text-muted-foreground">
            {{ t('public.checkout.thanks.provider') }}
          </dt>
          <dd class="font-medium text-foreground">
            {{ props.providerLabel(props.grant.provider) }}
          </dd>
        </div>
        <Separator />
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">
            {{ t('public.checkout.thanks.marketingConsent') }}
          </dt>
          <dd class="text-foreground">
            {{
              props.grant.marketingConsent
                ? t('public.checkout.thanks.consentYes')
                : t('public.checkout.thanks.consentNo')
            }}
          </dd>
        </div>
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">
            {{ t('public.checkout.thanks.createdAt') }}
          </dt>
          <dd class="tabular-nums text-foreground">
            {{ formatDate(props.grant.createdAt) }}
          </dd>
        </div>
      </dl>

      <div class="flex flex-wrap items-center gap-3 border-t border-border/70 bg-muted/20 px-6 py-4">
        <Link href="/checkout/public" :class="outlineLinkClass">
          <ArrowLeft class="size-4" aria-hidden="true" />
          <span>{{ t('public.checkout.thanks.backToCheckout') }}</span>
        </Link>
        <Link href="/" :class="primaryLinkClass">
          {{ t('public.checkout.thanks.backHome') }}
        </Link>
      </div>
    </section>
  </div>

  <!-- Inline PIX QR code outcome -->
  <section
    v-else-if="props.pix !== null"
    :aria-label="t('public.checkout.pixTitle')"
    class="mx-auto grid w-full max-w-xl overflow-hidden rounded-xl border border-border/80 bg-card"
  >
    <div class="grid gap-1.5 border-b border-border/70 bg-muted/35 px-6 py-5">
      <div class="flex items-center gap-2.5">
        <QrCode class="size-5 shrink-0 text-primary" aria-hidden="true" />
        <h2 class="text-xl font-semibold tracking-tight text-foreground">
          {{ t('public.checkout.pixTitle') }}
        </h2>
      </div>
      <p class="text-sm text-muted-foreground">
        {{ t('public.checkout.pixDescription') }}
      </p>
    </div>

    <div class="grid gap-5 p-6">
      <dl
        v-if="props.pix.amountFormatted || props.pix.leadId"
        class="grid gap-2.5 rounded-lg border border-border/70 bg-muted/30 px-4 py-3 text-sm"
      >
        <div
          v-if="props.pix.amountFormatted"
          class="flex flex-wrap items-baseline justify-between gap-2"
        >
          <dt class="text-muted-foreground">{{ t('public.checkout.v2.pixAmountLabel') }}</dt>
          <dd class="font-semibold tabular-nums text-foreground">
            {{ props.pix.amountFormatted }}
          </dd>
        </div>
        <div
          v-if="props.pix.leadId"
          class="flex flex-wrap items-baseline justify-between gap-2"
        >
          <dt class="text-muted-foreground">{{ t('public.checkout.v2.pixRefLabel') }}</dt>
          <dd class="font-mono text-xs text-foreground break-all">{{ props.pix.leadId }}</dd>
        </div>
      </dl>

      <div class="grid gap-2">
        <span class="text-xs font-medium text-muted-foreground">
          {{ t('public.checkout.v2.pixCodeLabel') }}
        </span>
        <pre
          class="overflow-x-auto whitespace-pre-wrap break-all rounded-lg border border-border bg-muted/45 p-3.5 font-mono text-xs text-foreground"
        >{{ props.pix.qrCode }}</pre>
      </div>

      <div class="flex flex-wrap items-center gap-3">
        <Button
          type="button"
          variant="outline"
          class="min-h-11 sm:min-h-10"
          @click="copyText(props.pix.qrCode, 'pix')"
        >
          <Check v-if="pixCopied" class="size-4 text-success" aria-hidden="true" />
          <Copy v-else class="size-4" aria-hidden="true" />
          <span>
            {{ pixCopied ? t('public.checkout.pixCopied') : t('public.checkout.pixCopy') }}
          </span>
        </Button>

        <Link
          v-if="props.pix.thanksUrl"
          :href="props.pix.thanksUrl"
          :class="primaryLinkClass"
        >
          {{ t('public.checkout.pixCheckStatus') }}
        </Link>
      </div>
    </div>

    <div class="flex flex-wrap items-center gap-3 border-t border-border/70 bg-muted/20 px-6 py-4">
      <Button
        type="button"
        variant="ghost"
        class="min-h-11 sm:min-h-10"
        @click="emit('backToCheckout')"
      >
        <ArrowLeft class="size-4" aria-hidden="true" />
        <span>{{ t('public.checkout.thanks.backToCheckout') }}</span>
      </Button>
    </div>
  </section>
</template>

<script lang="ts">
  import { Link } from '@inertiajs/svelte';
  import {
    ArrowLeft,
    Check,
    CheckCircle2,
    CircleAlert,
    Clock,
    Copy,
    QrCode,
  } from '@lucide/svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Separator from '@/components/ui/Separator.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import type { BillingProviderId, PublicLeadGrantDto } from '@/types/billing';

  export interface PixReceiptOutcome {
    leadId: string;
    status: string;
    thanksUrl: string | null;
    qrCode: string;
    amountFormatted?: string;
  }

  interface GrantStatusMeta {
    variant: 'success' | 'warning' | 'destructive' | 'secondary';
    label: string;
    subtitle: string;
  }

  interface Props {
    grant?: PublicLeadGrantDto | null;
    grantStatusMeta?: GrantStatusMeta | null;
    pix?: PixReceiptOutcome | null;
    providerLabel: (id: BillingProviderId) => string;
    onBackToCheckout?: () => void;
  }

  let {
    grant = null,
    grantStatusMeta = null,
    pix = null,
    providerLabel,
    onBackToCheckout = undefined,
  }: Props = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatMoney = i18n.formatMoney;
  const formatDate = i18n.formatDate;

  let refCopied = $state(false);
  let pixCopied = $state(false);

  async function copyText(value: string, target: 'ref' | 'pix'): Promise<void> {
    if (!value || typeof navigator === 'undefined' || !navigator.clipboard?.writeText) {
      return;
    }
    try {
      await navigator.clipboard.writeText(value);
      if (target === 'ref') {
        refCopied = true;
      } else {
        pixCopied = true;
      }
    } catch {
      if (target === 'ref') {
        refCopied = false;
      } else {
        pixCopied = false;
      }
    }
  }

  const primaryLinkClass =
    'inline-flex min-h-11 items-center justify-center gap-2 rounded-lg bg-primary px-4 py-2 text-sm font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10';
  const outlineLinkClass =
    'inline-flex min-h-11 items-center justify-center gap-2 rounded-lg border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background sm:min-h-10';
</script>

<!-- State A: Thank-you / Grant receipt -->
{#if grant !== null && grantStatusMeta !== null}
  <div class="mx-auto grid w-full max-w-2xl gap-6">
    <div class="grid gap-2">
      <div class="flex flex-wrap items-center gap-3">
        <h1 class="text-2xl font-semibold tracking-tight text-foreground sm:text-3xl">
          {t('public.checkout.grantTitle')}
        </h1>
        <Badge variant={grantStatusMeta.variant}>
          {#if grant.status === 'granted' || grant.status === 'paid'}
            <CheckCircle2 class="size-3.5" aria-hidden="true" />
          {:else if grant.status === 'pending'}
            <Clock class="size-3.5" aria-hidden="true" />
          {:else if grant.status === 'failed'}
            <CircleAlert class="size-3.5" aria-hidden="true" />
          {/if}
          <span>{grantStatusMeta.label}</span>
        </Badge>
      </div>
      <p class="text-sm text-muted-foreground sm:text-base">
        {grantStatusMeta.subtitle}
      </p>
    </div>

    <section
      aria-label={t('public.checkout.v2.receiptMeta')}
      class="overflow-hidden rounded-xl border border-border/80 bg-card"
    >
      <div
        class="flex flex-wrap items-center justify-between gap-3 border-b border-border/70 bg-muted/35 px-6 py-4"
      >
        <div class="grid gap-0.5">
          <span class="text-xs text-muted-foreground">
            {t('public.checkout.grantAmount')}
          </span>
          <span class="text-2xl font-semibold tracking-tight tabular-nums text-foreground">
            {formatMoney({
              minorUnits: grant.amountMinor,
              currency: grant.currency,
            })}
          </span>
        </div>

        <Button
          type="button"
          variant="outline"
          class="min-h-11 sm:min-h-10"
          onclick={() => {
            void copyText(grant.leadId, 'ref');
          }}
        >
          {#if refCopied}
            <Check class="size-4 text-success" aria-hidden="true" />
          {:else}
            <Copy class="size-4" aria-hidden="true" />
          {/if}
          <span>
            {refCopied
              ? t('public.checkout.v2.receiptRefCopied')
              : t('public.checkout.v2.copyReceiptRef')}
          </span>
        </Button>
      </div>

      <dl class="grid gap-3.5 p-6 text-sm">
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{t('public.checkout.grantLeadId')}</dt>
          <dd class="font-mono text-xs text-foreground break-all">
            {grant.leadId}
          </dd>
        </div>
        <Separator />
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{t('public.checkout.grantEmail')}</dt>
          <dd class="font-medium text-foreground break-all">{grant.email}</dd>
        </div>
        {#if grant.name}
          <div class="flex flex-wrap items-baseline justify-between gap-2">
            <dt class="text-muted-foreground">{t('public.checkout.grantName')}</dt>
            <dd class="font-medium text-foreground">{grant.name}</dd>
          </div>
        {/if}
        <Separator />
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{t('public.checkout.grantPlan')}</dt>
          <dd class="font-medium text-foreground">{grant.planCode}</dd>
        </div>
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{t('public.checkout.grantMode')}</dt>
          <dd>
            <Badge variant="secondary">
              {grant.pricingMode === 'pay_what_you_want'
                ? t('public.checkout.pricingModePwyw')
                : t('public.checkout.pricingModeFixed')}
            </Badge>
          </dd>
        </div>
        {#if grant.provider}
          <div class="flex flex-wrap items-baseline justify-between gap-2">
            <dt class="text-muted-foreground">{t('public.checkout.grantProvider')}</dt>
            <dd class="font-medium text-foreground">
              {providerLabel(grant.provider)}
            </dd>
          </div>
        {/if}
        <Separator />
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{t('public.checkout.marketingConsentLabel')}</dt>
          <dd class="text-foreground">
            {grant.marketingConsent
              ? t('public.checkout.grantMarketingOptIn')
              : t('public.checkout.grantMarketingOptOut')}
          </dd>
        </div>
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <dt class="text-muted-foreground">{t('public.checkout.grantCreatedAt')}</dt>
          <dd class="tabular-nums text-foreground">
            {formatDate(grant.createdAt)}
          </dd>
        </div>
      </dl>

      <div class="flex flex-wrap items-center gap-3 border-t border-border/70 bg-muted/20 px-6 py-4">
        <Link href="/checkout/public" class={outlineLinkClass}>
          <ArrowLeft class="size-4" aria-hidden="true" />
          <span>{t('public.checkout.grantNewCheckout')}</span>
        </Link>
        <Link href="/" class={primaryLinkClass}>
          {t('public.checkout.backToHome')}
        </Link>
      </div>
    </section>
  </div>
{:else if pix !== null}
  <!-- Inline PIX QR code outcome -->
  <section
    aria-label={t('public.checkout.qrTitle')}
    class="mx-auto grid w-full max-w-xl overflow-hidden rounded-xl border border-border/80 bg-card"
  >
    <div class="grid gap-1.5 border-b border-border/70 bg-muted/35 px-6 py-5">
      <div class="flex items-center gap-2.5">
        <QrCode class="size-5 shrink-0 text-primary" aria-hidden="true" />
        <h2 class="text-xl font-semibold tracking-tight text-foreground">
          {t('public.checkout.qrTitle')}
        </h2>
      </div>
      <p class="text-sm text-muted-foreground">
        {t('public.checkout.qrDescription')}
      </p>
    </div>

    <div class="grid gap-5 p-6">
      {#if pix.amountFormatted || pix.leadId}
        <dl class="grid gap-2.5 rounded-lg border border-border/70 bg-muted/30 px-4 py-3 text-sm">
          {#if pix.amountFormatted}
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <dt class="text-muted-foreground">{t('public.checkout.v2.pixAmountLabel')}</dt>
              <dd class="font-semibold tabular-nums text-foreground">
                {pix.amountFormatted}
              </dd>
            </div>
          {/if}
          {#if pix.leadId}
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <dt class="text-muted-foreground">{t('public.checkout.v2.pixRefLabel')}</dt>
              <dd class="font-mono text-xs text-foreground break-all">{pix.leadId}</dd>
            </div>
          {/if}
        </dl>
      {/if}

      <div class="grid gap-2">
        <span class="text-xs font-medium text-muted-foreground">
          {t('public.checkout.v2.pixCodeLabel')}
        </span>
        <pre
          class="overflow-x-auto whitespace-pre-wrap break-all rounded-lg border border-border bg-muted/45 p-3.5 font-mono text-xs text-foreground"
        >{pix.qrCode}</pre>
      </div>

      <div class="flex flex-wrap items-center gap-3">
        <Button
          type="button"
          variant="outline"
          class="min-h-11 sm:min-h-10"
          onclick={() => {
            void copyText(pix.qrCode, 'pix');
          }}
        >
          {#if pixCopied}
            <Check class="size-4 text-success" aria-hidden="true" />
          {:else}
            <Copy class="size-4" aria-hidden="true" />
          {/if}
          <span>
            {pixCopied ? t('public.checkout.qrCopied') : t('public.checkout.qrCopy')}
          </span>
        </Button>

        {#if pix.thanksUrl}
          <Link href={pix.thanksUrl} class={primaryLinkClass}>
            {t('public.checkout.qrViewConfirmation')}
          </Link>
        {/if}
      </div>
    </div>

    <div class="flex flex-wrap items-center gap-3 border-t border-border/70 bg-muted/20 px-6 py-4">
      <Button
        type="button"
        variant="ghost"
        class="min-h-11 sm:min-h-10"
        onclick={() => onBackToCheckout?.()}
      >
        <ArrowLeft class="size-4" aria-hidden="true" />
        <span>{t('public.checkout.grantNewCheckout')}</span>
      </Button>
    </div>
  </section>
{/if}

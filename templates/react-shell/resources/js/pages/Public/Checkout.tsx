import { useMemo, useState, type FormEvent } from 'react';
import { Head, Link, router } from '@inertiajs/react';
import {
  AlertCircle,
  ArrowLeft,
  ArrowRight,
  Check,
  CheckCircle2,
  Clock,
  Gift,
  Home,
  Loader2,
  Sparkles,
  XCircle,
} from 'lucide-react';
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
  Input,
  Label,
  Separator,
  type BadgeProps,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import PublicLayout from '@/layouts/PublicLayout';
import { minorUnitExponent } from '@/lib/i18n';
import { cn } from '@/lib/utils';
import { isValidEmail } from '@/lib/validation';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import type {
  BillingProviderId,
  PlanPriceDto,
  PricingModeDto,
  ProviderCapabilityDto,
  PublicCheckoutPageProps,
  PublicCheckoutPlanDto,
  PublicLeadGrantDto,
} from '@/types/billing';

const MAX_GUEST_NAME_LENGTH = 120;
const BRL_MIN_PAID_MINOR = 100;
const DEFAULT_MIN_PAID_MINOR = 50;

const KNOWN_STATUS_KEYS: ReadonlySet<string> = new Set(['granted', 'paid', 'pending', 'failed']);

function hasControlChars(value: string): boolean {
  for (let i = 0; i < value.length; i += 1) {
    const code = value.charCodeAt(i);
    if (code <= 0x1f || code === 0x7f) {
      return true;
    }
  }
  return false;
}

function safeExternalCheckoutUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (
    trimmed === '' ||
    hasControlChars(trimmed) ||
    trimmed.includes('\\') ||
    trimmed.startsWith('//')
  ) {
    return null;
  }
  try {
    const parsed = new URL(trimmed);
    if (
      (parsed.protocol === 'https:' || parsed.protocol === 'http:') &&
      parsed.username === '' &&
      parsed.password === ''
    ) {
      return parsed.toString();
    }
  } catch {
    return null;
  }
  return null;
}

function safeThanksPath(raw: string): string | null {
  const trimmed = raw.trim();
  if (
    trimmed === '' ||
    hasControlChars(trimmed) ||
    trimmed.includes('\\') ||
    trimmed.startsWith('//') ||
    !trimmed.startsWith('/checkout/public')
  ) {
    return null;
  }
  try {
    const origin = typeof window !== 'undefined' ? window.location.origin : 'http://localhost';
    const parsed = new URL(trimmed, origin);
    if (parsed.origin === origin && parsed.pathname.startsWith('/checkout/public')) {
      return `${parsed.pathname}${parsed.search}${parsed.hash}`;
    }
  } catch {
    return null;
  }
  return null;
}

function readOutcomeUrls(payload: unknown): { checkoutUrl: string; thanksUrl: string } {
  if (typeof payload !== 'object' || payload === null) {
    return { checkoutUrl: '', thanksUrl: '' };
  }
  const record = payload as Record<string, unknown>;
  const rawCheckout = record.checkoutUrl ?? record.checkout_url;
  const rawThanks = record.thanksUrl ?? record.thanks_url;
  return {
    checkoutUrl: typeof rawCheckout === 'string' ? rawCheckout : '',
    thanksUrl: typeof rawThanks === 'string' ? rawThanks : '',
  };
}

function decimalSeparatorForLocale(localeTag: string): string {
  try {
    const parts = new Intl.NumberFormat(localeTag).formatToParts(1.1);
    const decimal = parts.find((part) => part.type === 'decimal')?.value;
    if (decimal === ',' || decimal === '.') {
      return decimal;
    }
  } catch {
    // Fall back to primary subtag below.
  }
  return localeTag.trim().toLowerCase().startsWith('pt') ? ',' : '.';
}

function formatMinorToInput(minorUnits: number, currency: string, localeTag: string): string {
  const exponent = minorUnitExponent(currency);
  const safeMinor = Math.max(0, Math.trunc(minorUnits));
  if (exponent === 0) {
    return String(safeMinor);
  }
  const digits = String(safeMinor).padStart(exponent + 1, '0');
  const whole = digits.slice(0, digits.length - exponent);
  const frac = digits.slice(digits.length - exponent);
  return `${whole}${decimalSeparatorForLocale(localeTag)}${frac}`;
}

function currencyPrefix(currency: string, localeTag: string): string {
  const code = currency.trim().toUpperCase();
  try {
    const parts = new Intl.NumberFormat(localeTag, {
      style: 'currency',
      currency: code,
    }).formatToParts(0);
    const symbol = parts.find((part) => part.type === 'currency')?.value;
    if (symbol) {
      return symbol;
    }
  } catch {
    // Fall back to ISO currency code below.
  }
  return code;
}

function isValidThousandsGrouping(wholeRaw: string, thouSep: string): boolean {
  const groups = wholeRaw.split(thouSep);
  if (groups.length < 2) {
    return false;
  }
  const firstGroup = groups[0];
  if (!firstGroup || !/^\d{1,3}$/.test(firstGroup)) {
    return false;
  }
  for (let index = 1; index < groups.length; index += 1) {
    const group = groups[index];
    if (!group || !/^\d{3}$/.test(group)) {
      return false;
    }
  }
  return true;
}

/**
 * Parse a localized decimal amount into exact integer minor units using pure
 * string/BigInt arithmetic (no floating-point rounding drift).
 */
function parseDecimalToMinor(raw: string, currency: string): number | null {
  const code = currency.trim().toUpperCase();
  const escapedCode = code.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const cleaned = raw
    .trim()
    .replace(/^R\$\s*/i, '')
    .replace(/^US\$\s*/i, '')
    .replace(/^[$€£¥]\s*/, '')
    .replace(escapedCode ? new RegExp(`^${escapedCode}\\s*`, 'i') : /$^/, '')
    .trim();

  if (cleaned === '' || !/^[0-9.,]+$/.test(cleaned) || !/\d/.test(cleaned)) {
    return null;
  }

  const exponent = minorUnitExponent(code);
  const dotCount = (cleaned.match(/\./g) ?? []).length;
  const commaCount = (cleaned.match(/,/g) ?? []).length;

  let wholeDigits = '';
  let fracRaw = '';

  if (dotCount > 0 && commaCount > 0) {
    const lastDot = cleaned.lastIndexOf('.');
    const lastComma = cleaned.lastIndexOf(',');
    const decSep = lastDot > lastComma ? '.' : ',';
    const thouSep = decSep === '.' ? ',' : '.';
    const decCount = decSep === '.' ? dotCount : commaCount;
    if (decCount !== 1) {
      return null;
    }
    const splitIndex = cleaned.lastIndexOf(decSep);
    const wholeRaw = cleaned.slice(0, splitIndex);
    fracRaw = cleaned.slice(splitIndex + 1);
    if (fracRaw === '' || !/^\d+$/.test(fracRaw)) {
      return null;
    }
    if (wholeRaw !== '' && !/^\d+$/.test(wholeRaw)) {
      if (!isValidThousandsGrouping(wholeRaw, thouSep)) {
        return null;
      }
      wholeDigits = wholeRaw.split(thouSep).join('');
    } else {
      wholeDigits = wholeRaw;
    }
  } else if (dotCount > 0 || commaCount > 0) {
    const sep = dotCount > 0 ? '.' : ',';
    const sepCount = dotCount > 0 ? dotCount : commaCount;
    if (sepCount > 1) {
      if (!isValidThousandsGrouping(cleaned, sep)) {
        return null;
      }
      wholeDigits = cleaned.split(sep).join('');
      fracRaw = '';
    } else {
      const splitIndex = cleaned.indexOf(sep);
      const wholeRaw = cleaned.slice(0, splitIndex);
      fracRaw = cleaned.slice(splitIndex + 1);
      if (fracRaw === '' || !/^\d+$/.test(fracRaw)) {
        return null;
      }
      if (wholeRaw !== '' && !/^\d+$/.test(wholeRaw)) {
        return null;
      }
      wholeDigits = wholeRaw;
    }
  } else {
    wholeDigits = cleaned;
    fracRaw = '';
  }

  if (fracRaw.length > exponent) {
    return null;
  }

  const normalizedWhole = wholeDigits.replace(/^0+/, '') || '0';
  const paddedFrac = fracRaw.padEnd(exponent, '0');
  const combined = normalizedWhole + paddedFrac;

  let minorBig: bigint;
  try {
    minorBig = BigInt(combined === '' ? '0' : combined);
  } catch {
    return null;
  }

  if (minorBig < 0n || minorBig > BigInt(Number.MAX_SAFE_INTEGER)) {
    return null;
  }
  return Number(minorBig);
}

function activePricesForPlan(plan: PublicCheckoutPlanDto): PlanPriceDto[] {
  const active = plan.prices.filter((price) => price.active);
  return active.length > 0 ? active : plan.prices;
}

function paidFloorForCurrency(currency: string): number {
  return currency.trim().toUpperCase() === 'BRL' ? BRL_MIN_PAID_MINOR : DEFAULT_MIN_PAID_MINOR;
}

function buildPresetAmounts(price: PlanPriceDto): number[] {
  const values = new Set<number>();
  if (price.minAmountMinor === 0) {
    values.add(0);
  }
  for (const preset of price.presetAmountsMinor) {
    if (Number.isInteger(preset) && preset >= 0) {
      values.add(preset);
    }
  }
  return Array.from(values).sort((a, b) => a - b);
}

function findProviderCapability(
  providers: readonly ProviderCapabilityDto[],
  price: PlanPriceDto,
): ProviderCapabilityDto | null {
  const exact = providers.find(
    (entry) => entry.provider === price.provider && entry.environment === price.environment,
  );
  if (exact) {
    return exact;
  }
  return providers.find((entry) => entry.provider === price.provider) ?? null;
}

function isPixProvider(provider: BillingProviderId): boolean {
  return provider === 'abacate_pay' || provider === 'woovi';
}

function grantBadgeVariant(status: string): BadgeProps['variant'] {
  if (status === 'granted' || status === 'paid') {
    return 'success';
  }
  if (status === 'pending') {
    return 'warning';
  }
  if (status === 'failed') {
    return 'destructive';
  }
  return 'secondary';
}

function GrantStatusIcon({ status }: { status: string }) {
  if (status === 'granted' || status === 'paid') {
    return <CheckCircle2 className="size-3.5 shrink-0" aria-hidden="true" />;
  }
  if (status === 'pending') {
    return <Clock className="size-3.5 shrink-0" aria-hidden="true" />;
  }
  if (status === 'failed') {
    return <XCircle className="size-3.5 shrink-0" aria-hidden="true" />;
  }
  return null;
}

function providerDisplayName(
  provider: BillingProviderId,
  t: (key: string, params?: Record<string, string | number>) => string,
): string {
  const key = `billing.provider.${provider}`;
  const label = t(key);
  return label === key ? provider : label;
}

function pricingModeLabel(
  mode: PricingModeDto,
  t: (key: string, params?: Record<string, string | number>) => string,
): string {
  return mode === 'pay_what_you_want'
    ? t('public.checkout.pricePwyw')
    : t('public.checkout.priceFixed');
}

interface ThanksViewProps {
  grant: PublicLeadGrantDto;
  plans: readonly PublicCheckoutPlanDto[];
  appName: string;
}

function ThanksView({ grant, plans, appName }: ThanksViewProps) {
  const { t, formatDate, formatMoney } = useI18n();

  const planName = plans.find((plan) => plan.planCode === grant.planCode)?.name ?? grant.planCode;
  const statusLabel = KNOWN_STATUS_KEYS.has(grant.status)
    ? t(`public.checkout.thanks.badge.${grant.status}`)
    : grant.status;
  const formattedAmount =
    grant.amountMinor === 0
      ? t('public.checkout.thanks.free')
      : formatMoney({ minorUnits: grant.amountMinor, currency: grant.currency });

  return (
    <section className="mx-auto max-w-2xl space-y-6" aria-labelledby="checkout-thanks-heading">
      <div className="space-y-2 text-center sm:text-left">
        <div className="flex flex-wrap items-center justify-center gap-3 sm:justify-start">
          <h1
            id="checkout-thanks-heading"
            className="text-2xl font-semibold tracking-tight sm:text-3xl"
          >
            {t('public.checkout.thanks.title')}
          </h1>
          <Badge variant={grantBadgeVariant(grant.status)}>
            <GrantStatusIcon status={grant.status} />
            <span>{statusLabel}</span>
          </Badge>
        </div>
        <p className="text-sm text-muted-foreground sm:text-base">
          {t('public.checkout.thanks.description', { app: appName })}
        </p>
      </div>

      <Card>
        <CardContent className="p-6">
          <dl className="divide-y divide-border text-sm">
            <div className="flex flex-col gap-1 py-3 first:pt-0 sm:flex-row sm:items-center sm:justify-between">
              <dt className="text-muted-foreground">{t('public.checkout.thanks.leadId')}</dt>
              <dd className="break-all font-mono text-xs text-foreground sm:text-sm">
                {grant.leadId}
              </dd>
            </div>

            <div className="flex flex-col gap-1 py-3 sm:flex-row sm:items-center sm:justify-between">
              <dt className="text-muted-foreground">{t('public.checkout.thanks.plan')}</dt>
              <dd className="font-medium text-foreground">{planName}</dd>
            </div>

            <div className="flex flex-col gap-1 py-3 sm:flex-row sm:items-center sm:justify-between">
              <dt className="text-muted-foreground">{t('public.checkout.thanks.email')}</dt>
              <dd className="break-all text-foreground">{grant.email}</dd>
            </div>

            {grant.name ? (
              <div className="flex flex-col gap-1 py-3 sm:flex-row sm:items-center sm:justify-between">
                <dt className="text-muted-foreground">{t('public.checkout.thanks.name')}</dt>
                <dd className="text-foreground">{grant.name}</dd>
              </div>
            ) : null}

            <div className="flex flex-col gap-1 py-3 sm:flex-row sm:items-center sm:justify-between">
              <dt className="text-muted-foreground">{t('public.checkout.thanks.amount')}</dt>
              <dd className="font-semibold tabular-nums text-foreground">{formattedAmount}</dd>
            </div>

            <div className="flex flex-col gap-1 py-3 sm:flex-row sm:items-center sm:justify-between">
              <dt className="text-muted-foreground">{t('public.checkout.thanks.pricingMode')}</dt>
              <dd className="text-foreground">{pricingModeLabel(grant.pricingMode, t)}</dd>
            </div>

            {grant.provider ? (
              <div className="flex flex-col gap-1 py-3 sm:flex-row sm:items-center sm:justify-between">
                <dt className="text-muted-foreground">{t('public.checkout.thanks.provider')}</dt>
                <dd className="text-foreground">{providerDisplayName(grant.provider, t)}</dd>
              </div>
            ) : null}

            <div className="flex flex-col gap-1 py-3 sm:flex-row sm:items-center sm:justify-between">
              <dt className="text-muted-foreground">
                {t('public.checkout.thanks.marketingConsent')}
              </dt>
              <dd className="text-foreground">
                {grant.marketingConsent
                  ? t('public.checkout.thanks.marketingYes')
                  : t('public.checkout.thanks.marketingNo')}
              </dd>
            </div>

            <div className="flex flex-col gap-1 py-3 last:pb-0 sm:flex-row sm:items-center sm:justify-between">
              <dt className="text-muted-foreground">{t('public.checkout.thanks.createdAt')}</dt>
              <dd className="tabular-nums text-foreground">{formatDate(grant.createdAt)}</dd>
            </div>
          </dl>
        </CardContent>

        <CardFooter className="flex flex-wrap gap-3 border-t border-border/60 pt-5">
          <Button asChild variant="outline">
            <Link href="/checkout/public">
              <ArrowLeft className="size-4" aria-hidden="true" />
              <span>{t('public.checkout.thanks.backToCheckout')}</span>
            </Link>
          </Button>
          <Button asChild>
            <Link href="/">
              <Home className="size-4" aria-hidden="true" />
              <span>{t('public.checkout.thanks.backHome')}</span>
            </Link>
          </Button>
        </CardFooter>
      </Card>
    </section>
  );
}

interface FieldErrors {
  email?: string;
  name?: string;
  amount?: string;
  price?: string;
  taxId?: string;
}

export function Checkout(props: PublicCheckoutPageProps) {
  const { shell } = useShell();
  const { locale, t, formatMoney } = useI18n();

  const initialPlan = props.plans[0] ?? null;
  const initialPrice = initialPlan ? (activePricesForPlan(initialPlan)[0] ?? null) : null;

  const [selectedPlanId, setSelectedPlanId] = useState<string>(() => initialPlan?.id ?? '');
  const [selectedPriceId, setSelectedPriceId] = useState<string>(() => initialPrice?.id ?? '');
  const [amountInput, setAmountInput] = useState<string>(() => {
    if (!initialPrice || initialPrice.pricingMode !== 'pay_what_you_want') {
      return '';
    }
    return formatMinorToInput(initialPrice.amount.minorUnits, initialPrice.amount.currency, locale.locale);
  });
  const [amountTouched, setAmountTouched] = useState(false);

  const [email, setEmail] = useState('');
  const [name, setName] = useState('');
  const [taxId, setTaxId] = useState('');
  const [phone, setPhone] = useState('');
  const [marketingConsent, setMarketingConsent] = useState(false);

  const [fieldErrors, setFieldErrors] = useState<FieldErrors>({});
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  const selectedPlan = useMemo<PublicCheckoutPlanDto | null>(
    () => props.plans.find((plan) => plan.id === selectedPlanId) ?? props.plans[0] ?? null,
    [props.plans, selectedPlanId],
  );

  const availablePrices = useMemo<PlanPriceDto[]>(
    () => (selectedPlan ? activePricesForPlan(selectedPlan) : []),
    [selectedPlan],
  );

  const selectedPrice = useMemo<PlanPriceDto | null>(
    () => availablePrices.find((price) => price.id === selectedPriceId) ?? availablePrices[0] ?? null,
    [availablePrices, selectedPriceId],
  );

  const evaluateAmount = useMemo(() => {
    if (!selectedPrice) {
      return { amountMinor: null as number | null, error: null as string | null };
    }
    if (selectedPrice.pricingMode === 'fixed') {
      return { amountMinor: selectedPrice.amount.minorUnits, error: null as string | null };
    }
    const currency = selectedPrice.amount.currency;
    const parsed = parseDecimalToMinor(amountInput, currency);
    if (parsed === null) {
      return {
        amountMinor: null,
        error: t('public.checkout.validation.amountInvalid'),
      };
    }
    if (parsed < selectedPrice.minAmountMinor) {
      return {
        amountMinor: parsed,
        error: t('public.checkout.validation.amountBelowMin', {
          min: formatMoney({ minorUnits: selectedPrice.minAmountMinor, currency }),
        }),
      };
    }
    if (selectedPrice.maxAmountMinor !== null && parsed > selectedPrice.maxAmountMinor) {
      return {
        amountMinor: parsed,
        error: t('public.checkout.validation.amountAboveMax', {
          max: formatMoney({ minorUnits: selectedPrice.maxAmountMinor, currency }),
        }),
      };
    }
    const floor = paidFloorForCurrency(currency);
    if (parsed > 0 && parsed < floor) {
      return {
        amountMinor: parsed,
        error: t('public.checkout.validation.amountBelowFloor', {
          floor: formatMoney({ minorUnits: floor, currency }),
        }),
      };
    }
    return { amountMinor: parsed, error: null as string | null };
  }, [amountInput, formatMoney, selectedPrice, t]);

  const presetAmounts = useMemo(
    () => (selectedPrice && selectedPrice.pricingMode === 'pay_what_you_want' ? buildPresetAmounts(selectedPrice) : []),
    [selectedPrice],
  );

  const matchingCapability = useMemo(
    () => (selectedPrice ? findProviderCapability(props.providers, selectedPrice) : null),
    [props.providers, selectedPrice],
  );

  const resolvedAmountMinor = evaluateAmount.amountMinor;
  const showFreeCallout =
    selectedPrice !== null &&
    selectedPrice.pricingMode === 'pay_what_you_want' &&
    selectedPrice.minAmountMinor === 0 &&
    evaluateAmount.error === null &&
    resolvedAmountMinor === 0;

  const showPayerSection =
    selectedPrice !== null &&
    resolvedAmountMinor !== null &&
    resolvedAmountMinor > 0 &&
    isPixProvider(selectedPrice.provider) &&
    matchingCapability !== null &&
    matchingCapability.pixTaxIdPolicy !== 'prohibited';

  const taxIdRequired =
    showPayerSection &&
    matchingCapability !== null &&
    matchingCapability.pixTaxIdPolicy === 'required';

  const visibleAmountError =
    fieldErrors.amount ?? (amountTouched ? evaluateAmount.error : null);

  function selectPlan(plan: PublicCheckoutPlanDto): void {
    setSelectedPlanId(plan.id);
    const nextPrices = activePricesForPlan(plan);
    const nextPrice = nextPrices[0] ?? null;
    setSelectedPriceId(nextPrice?.id ?? '');
    if (nextPrice && nextPrice.pricingMode === 'pay_what_you_want') {
      setAmountInput(
        formatMinorToInput(nextPrice.amount.minorUnits, nextPrice.amount.currency, locale.locale),
      );
    } else {
      setAmountInput('');
    }
    setAmountTouched(false);
    setFieldErrors((prev) => ({ ...prev, amount: undefined, price: undefined }));
    setSubmitError(null);
  }

  function selectPrice(price: PlanPriceDto): void {
    setSelectedPriceId(price.id);
    if (price.pricingMode === 'pay_what_you_want') {
      setAmountInput(
        formatMinorToInput(price.amount.minorUnits, price.amount.currency, locale.locale),
      );
    } else {
      setAmountInput('');
    }
    setAmountTouched(false);
    setFieldErrors((prev) => ({ ...prev, amount: undefined, price: undefined }));
    setSubmitError(null);
  }

  function applyPreset(minorUnits: number): void {
    if (!selectedPrice) {
      return;
    }
    setAmountInput(
      formatMinorToInput(minorUnits, selectedPrice.amount.currency, locale.locale),
    );
    setAmountTouched(true);
    setFieldErrors((prev) => ({ ...prev, amount: undefined }));
    setSubmitError(null);
  }

  async function handleSubmit(event: FormEvent<HTMLFormElement>): Promise<void> {
    event.preventDefault();
    setSubmitError(null);

    const nextErrors: FieldErrors = {};
    if (!selectedPlan || !selectedPrice) {
      nextErrors.price = t('public.checkout.validation.selectPrice');
    }

    const trimmedEmail = email.trim();
    if (trimmedEmail === '') {
      nextErrors.email = t('public.checkout.validation.emailRequired');
    } else if (!isValidEmail(trimmedEmail)) {
      nextErrors.email = t('public.checkout.validation.emailInvalid');
    }

    const trimmedName = name.trim();
    if (trimmedName.length > MAX_GUEST_NAME_LENGTH) {
      nextErrors.name = t('public.checkout.validation.nameTooLong', {
        max: MAX_GUEST_NAME_LENGTH,
      });
    }

    if (selectedPrice && selectedPrice.pricingMode === 'pay_what_you_want') {
      setAmountTouched(true);
      if (evaluateAmount.error !== null || evaluateAmount.amountMinor === null) {
        nextErrors.amount = evaluateAmount.error ?? t('public.checkout.validation.amountInvalid');
      }
    }

    const trimmedTaxId = taxId.trim();
    if (taxIdRequired && trimmedTaxId === '') {
      nextErrors.taxId = t('billing.taxIdPolicy.required');
    }

    setFieldErrors(nextErrors);
    if (
      nextErrors.price ||
      nextErrors.email ||
      nextErrors.name ||
      nextErrors.amount ||
      nextErrors.taxId ||
      !selectedPlan ||
      !selectedPrice ||
      evaluateAmount.amountMinor === null
    ) {
      return;
    }

    const trimmedPhone = phone.trim();
    const payer =
      showPayerSection && (trimmedTaxId !== '' || trimmedPhone !== '')
        ? {
            email: trimmedEmail,
            ...(trimmedName !== '' ? { name: trimmedName } : {}),
            ...(trimmedTaxId !== '' ? { taxId: trimmedTaxId } : {}),
            ...(trimmedPhone !== '' ? { phone: trimmedPhone } : {}),
          }
        : undefined;

    const payload = {
      email: trimmedEmail,
      ...(trimmedName !== '' ? { name: trimmedName } : {}),
      priceId: selectedPrice.id,
      planCode: selectedPlan.planCode,
      amountMinor: evaluateAmount.amountMinor,
      provider: selectedPrice.provider,
      environment: selectedPrice.environment,
      marketingConsent,
      ...(payer ? { payer } : {}),
    };

    setSubmitting(true);
    try {
      const response = await fetch('/checkout/public', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify(payload),
      });

      const body: unknown = await response.json().catch(() => null);
      if (!response.ok) {
        setSubmitError(extractErrorMessage(body, t('public.checkout.errorGeneric')));
        return;
      }

      const { checkoutUrl, thanksUrl } = readOutcomeUrls(body);
      const safeExternal = safeExternalCheckoutUrl(checkoutUrl);
      if (safeExternal !== null) {
        window.location.assign(safeExternal);
        return;
      }

      const safeThanks = safeThanksPath(thanksUrl);
      if (safeThanks !== null) {
        router.visit(safeThanks);
        return;
      }

      setSubmitError(t('public.checkout.errorGeneric'));
    } catch {
      setSubmitError(t('public.checkout.errorGeneric'));
    } finally {
      setSubmitting(false);
    }
  }

  if (props.grant !== null) {
    return (
      <PublicLayout maxWidth="4xl">
        <Head title={t('public.checkout.thanks.title')} />
        <ThanksView grant={props.grant} plans={props.plans} appName={shell.appName} />
      </PublicLayout>
    );
  }

  if (props.plans.length === 0) {
    return (
      <PublicLayout maxWidth="4xl">
        <Head title={t('public.checkout.title')} />
        <section className="mx-auto max-w-xl space-y-6" aria-labelledby="checkout-heading">
          <div className="space-y-2 text-center">
            <h1 id="checkout-heading" className="text-2xl font-semibold tracking-tight sm:text-3xl">
              {t('public.checkout.title')}
            </h1>
            <p className="text-sm text-muted-foreground sm:text-base">
              {t('public.checkout.description', { app: shell.appName })}
            </p>
          </div>
          <Card>
            <CardHeader>
              <CardTitle>{t('public.checkout.noPlansTitle')}</CardTitle>
              <CardDescription>{t('public.checkout.noPlansDescription')}</CardDescription>
            </CardHeader>
            <CardFooter>
              <Button asChild>
                <Link href="/contact">{t('public.checkout.contactLink')}</Link>
              </Button>
            </CardFooter>
          </Card>
        </section>
      </PublicLayout>
    );
  }

  const rangeHint =
    selectedPrice && selectedPrice.pricingMode === 'pay_what_you_want'
      ? selectedPrice.maxAmountMinor !== null
        ? t('public.checkout.amountRangeWithMax', {
            min:
              selectedPrice.minAmountMinor === 0
                ? t('public.checkout.presetFree')
                : formatMoney({
                    minorUnits: selectedPrice.minAmountMinor,
                    currency: selectedPrice.amount.currency,
                  }),
            max: formatMoney({
              minorUnits: selectedPrice.maxAmountMinor,
              currency: selectedPrice.amount.currency,
            }),
          })
        : t('public.checkout.amountRangeNoMax', {
            min:
              selectedPrice.minAmountMinor === 0
                ? t('public.checkout.presetFree')
                : formatMoney({
                    minorUnits: selectedPrice.minAmountMinor,
                    currency: selectedPrice.amount.currency,
                  }),
          })
      : null;

  const isFreeSubmission =
    selectedPrice !== null &&
    ((selectedPrice.pricingMode === 'pay_what_you_want' &&
      selectedPrice.minAmountMinor === 0 &&
      evaluateAmount.error === null &&
      resolvedAmountMinor === 0) ||
      (selectedPrice.pricingMode === 'fixed' && selectedPrice.amount.minorUnits === 0));

  const submitLabel = submitting
    ? t('public.checkout.submitting')
    : isFreeSubmission
      ? t('public.checkout.submitFree')
      : selectedPrice && resolvedAmountMinor !== null && resolvedAmountMinor > 0
        ? t('public.checkout.submitPaid', {
            amount: formatMoney({
              minorUnits: resolvedAmountMinor,
              currency: selectedPrice.amount.currency,
            }),
          })
        : t('public.checkout.submitPaid', {
            amount: selectedPrice
              ? formatMoney(selectedPrice.amount)
              : formatMoney({ minorUnits: 0, currency: props.defaultCurrency }),
          });

  const hasSuggestedPreset =
    selectedPrice !== null && presetAmounts.includes(selectedPrice.amount.minorUnits);

  return (
    <PublicLayout maxWidth="4xl">
      <Head title={t('public.checkout.title')} />

      <div className="space-y-8">
        <header className="space-y-2">
          <h1 className="text-2xl font-semibold tracking-tight sm:text-3xl">
            {t('public.checkout.title')}
          </h1>
          <p className="text-sm text-muted-foreground sm:text-base">
            {t('public.checkout.description', { app: shell.appName })}
          </p>
        </header>

        <form onSubmit={handleSubmit} noValidate className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_24rem] lg:items-start">
          {/* Left column: plan selection & pricing */}
          <div className="space-y-6">
            <section aria-labelledby="checkout-plans-heading" className="space-y-3">
              <h2 id="checkout-plans-heading" className="text-base font-semibold tracking-tight">
                {t('public.checkout.selectPlan')}
              </h2>

              <div className="grid gap-4 sm:grid-cols-2">
                {props.plans.map((plan) => {
                  const planPrices = activePricesForPlan(plan);
                  const previewPrice = planPrices[0] ?? null;
                  const isSelected = selectedPlan?.id === plan.id;

                  return (
                    <button
                      key={plan.id}
                      type="button"
                      aria-pressed={isSelected}
                      onClick={() => selectPlan(plan)}
                      className={cn(
                        'kit-card flex h-full flex-col rounded-xl border bg-card p-5 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                        isSelected
                          ? 'border-primary ring-1 ring-primary'
                          : 'border-border hover:border-primary/50',
                      )}
                    >
                      <div className="flex w-full items-start justify-between gap-2">
                        <h3 className="text-base font-semibold leading-snug text-card-foreground">
                          {plan.name}
                        </h3>
                        {previewPrice ? (
                          <Badge
                            variant={
                              previewPrice.pricingMode === 'pay_what_you_want'
                                ? 'info'
                                : 'secondary'
                            }
                            className="shrink-0"
                          >
                            {pricingModeLabel(previewPrice.pricingMode, t)}
                          </Badge>
                        ) : null}
                      </div>

                      {plan.description ? (
                        <p className="mt-1.5 text-sm text-muted-foreground">{plan.description}</p>
                      ) : null}

                      {previewPrice ? (
                        <div className="mt-4 flex items-baseline gap-1.5">
                          <span className="text-xl font-semibold tabular-nums text-foreground">
                            {previewPrice.pricingMode === 'pay_what_you_want' &&
                            previewPrice.minAmountMinor === 0 &&
                            previewPrice.amount.minorUnits === 0
                              ? t('public.checkout.presetFree')
                              : formatMoney(previewPrice.amount)}
                          </span>
                          {previewPrice.pricingMode === 'pay_what_you_want' ? (
                            <span className="text-xs text-muted-foreground">
                              {t('public.checkout.presetSuggested', {
                                amount:
                                  previewPrice.amount.minorUnits === 0
                                    ? t('public.checkout.presetFree')
                                    : formatMoney(previewPrice.amount),
                              })}
                            </span>
                          ) : null}
                        </div>
                      ) : null}

                      {plan.features.length > 0 ? (
                        <div className="mt-4 space-y-2 border-t border-border/60 pt-3">
                          <p className="text-xs font-medium text-muted-foreground">
                            {t('public.checkout.featuresHeading')}
                          </p>
                          <ul className="space-y-1.5 text-sm text-foreground">
                            {plan.features.map((feature) => (
                              <li key={feature} className="flex items-start gap-2">
                                <Check
                                  className="mt-0.5 size-4 shrink-0 text-primary"
                                  aria-hidden="true"
                                />
                                <span>{feature}</span>
                              </li>
                            ))}
                          </ul>
                        </div>
                      ) : null}
                    </button>
                  );
                })}
              </div>
            </section>

            {/* Price / provider option selector when plan has multiple active prices */}
            {selectedPlan && availablePrices.length > 1 ? (
              <Card>
                <CardHeader className="pb-3">
                  <CardTitle as="h2" className="text-base">
                    {t('public.checkout.selectOption')}
                  </CardTitle>
                </CardHeader>
                <CardContent className="grid gap-2 sm:grid-cols-2">
                  {availablePrices.map((price) => {
                    const isPriceSelected = selectedPrice?.id === price.id;
                    return (
                      <button
                        key={price.id}
                        type="button"
                        aria-pressed={isPriceSelected}
                        onClick={() => selectPrice(price)}
                        className={cn(
                          'flex min-h-11 items-center justify-between gap-2 rounded-lg border px-3.5 py-2.5 text-left text-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                          isPriceSelected
                            ? 'border-primary bg-primary/5 font-medium text-foreground'
                            : 'border-border bg-background text-foreground hover:border-primary/40',
                        )}
                      >
                        <span className="truncate">{providerDisplayName(price.provider, t)}</span>
                        <span className="shrink-0 tabular-nums text-muted-foreground">
                          {formatMoney(price.amount)}
                        </span>
                      </button>
                    );
                  })}
                </CardContent>
              </Card>
            ) : null}

            {/* Pricing card: PWYW or Fixed */}
            {selectedPrice ? (
              <Card>
                <CardHeader className="pb-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <CardTitle as="h2" className="text-base">
                      {t('public.checkout.amountLabel')}
                    </CardTitle>
                    <Badge
                      variant={
                        selectedPrice.pricingMode === 'pay_what_you_want' ? 'info' : 'secondary'
                      }
                    >
                      {selectedPrice.pricingMode === 'pay_what_you_want' ? (
                        <Sparkles className="size-3.5 shrink-0" aria-hidden="true" />
                      ) : null}
                      <span>{pricingModeLabel(selectedPrice.pricingMode, t)}</span>
                    </Badge>
                  </div>
                </CardHeader>

                <CardContent className="space-y-4">
                  {selectedPrice.pricingMode === 'pay_what_you_want' ? (
                    <>
                      {presetAmounts.length > 0 ? (
                        <div className="space-y-2">
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <span className="text-xs font-medium text-muted-foreground">
                              {t('public.checkout.presetsLabel')}
                            </span>
                            {!hasSuggestedPreset ? (
                              <span className="text-xs text-muted-foreground">
                                {t('public.checkout.presetSuggested', {
                                  amount: formatMoney(selectedPrice.amount),
                                })}
                              </span>
                            ) : null}
                          </div>
                          <div className="flex flex-wrap gap-2">
                            {presetAmounts.map((preset) => {
                              const isActivePreset =
                                evaluateAmount.error === null && resolvedAmountMinor === preset;
                              const isSuggested = preset === selectedPrice.amount.minorUnits;
                              const baseLabel =
                                preset === 0
                                  ? t('public.checkout.presetFree')
                                  : formatMoney({
                                      minorUnits: preset,
                                      currency: selectedPrice.amount.currency,
                                    });
                              const chipLabel =
                                isSuggested && preset > 0
                                  ? t('public.checkout.presetSuggested', { amount: baseLabel })
                                  : baseLabel;

                              return (
                                <Button
                                  key={preset}
                                  type="button"
                                  size="sm"
                                  variant={isActivePreset ? 'default' : 'outline'}
                                  aria-pressed={isActivePreset}
                                  onClick={() => applyPreset(preset)}
                                  className="tabular-nums"
                                >
                                  {chipLabel}
                                </Button>
                              );
                            })}
                          </div>
                        </div>
                      ) : null}

                      <div className="space-y-1.5">
                        <Label htmlFor="checkout-amount">{t('public.checkout.amountLabel')}</Label>
                        <div className="relative">
                          <span
                            className="pointer-events-none absolute inset-y-0 start-3 flex items-center text-sm font-medium text-muted-foreground"
                            aria-hidden="true"
                          >
                            {currencyPrefix(selectedPrice.amount.currency, locale.locale)}
                          </span>
                          <Input
                            id="checkout-amount"
                            name="amount"
                            type="text"
                            inputMode="decimal"
                            autoComplete="off"
                            value={amountInput}
                            onChange={(event) => {
                              setAmountInput(event.target.value);
                              setAmountTouched(true);
                              setFieldErrors((prev) => ({ ...prev, amount: undefined }));
                              setSubmitError(null);
                            }}
                            onBlur={() => setAmountTouched(true)}
                            aria-invalid={visibleAmountError ? 'true' : undefined}
                            aria-describedby={
                              visibleAmountError
                                ? 'checkout-amount-error'
                                : rangeHint
                                  ? 'checkout-amount-hint'
                                  : undefined
                            }
                            className="ps-12 tabular-nums"
                          />
                        </div>
                        {rangeHint ? (
                          <p id="checkout-amount-hint" className="text-xs text-muted-foreground">
                            {rangeHint}
                          </p>
                        ) : null}
                        {visibleAmountError ? (
                          <p
                            id="checkout-amount-error"
                            role="alert"
                            className="text-xs font-medium text-destructive"
                          >
                            {visibleAmountError}
                          </p>
                        ) : null}
                      </div>

                      {showFreeCallout ? (
                        <Alert variant="success" role="status">
                          <Gift className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
                          <div className="space-y-1">
                            <AlertTitle>{t('public.checkout.freeCalloutTitle')}</AlertTitle>
                            <AlertDescription>
                              {t('public.checkout.freeCalloutBody')}
                            </AlertDescription>
                          </div>
                        </Alert>
                      ) : null}
                    </>
                  ) : (
                    <p className="text-2xl font-semibold tabular-nums text-foreground">
                      {formatMoney(selectedPrice.amount)}
                    </p>
                  )}

                  {fieldErrors.price ? (
                    <p role="alert" className="text-xs font-medium text-destructive">
                      {fieldErrors.price}
                    </p>
                  ) : null}
                </CardContent>
              </Card>
            ) : null}
          </div>

          {/* Right column: guest details & submit */}
          <Card className="lg:sticky lg:top-6">
            <CardHeader>
              <CardTitle as="h2" className="text-base">
                {t('public.checkout.guestDetailsHeading')}
              </CardTitle>
            </CardHeader>

            <CardContent className="space-y-4">
              {submitError ? (
                <Alert variant="destructive" role="alert">
                  <AlertCircle
                    className="mt-0.5 size-4 shrink-0 text-destructive"
                    aria-hidden="true"
                  />
                  <AlertDescription className="text-foreground">{submitError}</AlertDescription>
                </Alert>
              ) : null}

              <div className="space-y-1.5">
                <Label htmlFor="checkout-email">{t('public.checkout.emailLabel')}</Label>
                <Input
                  id="checkout-email"
                  name="email"
                  type="email"
                  autoComplete="email"
                  required
                  placeholder={t('public.checkout.emailPlaceholder')}
                  value={email}
                  onChange={(event) => {
                    setEmail(event.target.value);
                    if (fieldErrors.email) {
                      setFieldErrors((prev) => ({ ...prev, email: undefined }));
                    }
                  }}
                  aria-invalid={fieldErrors.email ? 'true' : undefined}
                  aria-describedby={fieldErrors.email ? 'checkout-email-error' : undefined}
                />
                {fieldErrors.email ? (
                  <p
                    id="checkout-email-error"
                    role="alert"
                    className="text-xs font-medium text-destructive"
                  >
                    {fieldErrors.email}
                  </p>
                ) : null}
              </div>

              <div className="space-y-1.5">
                <Label htmlFor="checkout-name">{t('public.checkout.nameLabel')}</Label>
                <Input
                  id="checkout-name"
                  name="name"
                  type="text"
                  autoComplete="name"
                  maxLength={MAX_GUEST_NAME_LENGTH + 20}
                  placeholder={t('public.checkout.namePlaceholder')}
                  value={name}
                  onChange={(event) => {
                    setName(event.target.value);
                    if (fieldErrors.name) {
                      setFieldErrors((prev) => ({ ...prev, name: undefined }));
                    }
                  }}
                  aria-invalid={fieldErrors.name ? 'true' : undefined}
                  aria-describedby={fieldErrors.name ? 'checkout-name-error' : undefined}
                />
                {fieldErrors.name ? (
                  <p
                    id="checkout-name-error"
                    role="alert"
                    className="text-xs font-medium text-destructive"
                  >
                    {fieldErrors.name}
                  </p>
                ) : null}
              </div>

              {showPayerSection ? (
                <>
                  <Separator />
                  <div className="space-y-3">
                    <h3 className="text-sm font-semibold text-foreground">
                      {t('public.checkout.payerSectionHeading')}
                    </h3>

                    <div className="space-y-1.5">
                      <Label htmlFor="checkout-tax-id">{t('public.checkout.taxIdLabel')}</Label>
                      <Input
                        id="checkout-tax-id"
                        name="taxId"
                        type="text"
                        autoComplete="off"
                        required={taxIdRequired}
                        placeholder={t('public.checkout.taxIdPlaceholder')}
                        value={taxId}
                        onChange={(event) => {
                          setTaxId(event.target.value);
                          if (fieldErrors.taxId) {
                            setFieldErrors((prev) => ({ ...prev, taxId: undefined }));
                          }
                        }}
                        aria-invalid={fieldErrors.taxId ? 'true' : undefined}
                        aria-describedby={
                          fieldErrors.taxId ? 'checkout-tax-id-error' : 'checkout-tax-id-hint'
                        }
                      />
                      {fieldErrors.taxId ? (
                        <p
                          id="checkout-tax-id-error"
                          role="alert"
                          className="text-xs font-medium text-destructive"
                        >
                          {fieldErrors.taxId}
                        </p>
                      ) : (
                        <p id="checkout-tax-id-hint" className="text-xs text-muted-foreground">
                          {t(
                            taxIdRequired
                              ? 'billing.taxIdPolicy.required'
                              : 'billing.taxIdPolicy.optional',
                          )}
                        </p>
                      )}
                    </div>

                    <div className="space-y-1.5">
                      <Label htmlFor="checkout-phone">{t('public.checkout.phoneLabel')}</Label>
                      <Input
                        id="checkout-phone"
                        name="phone"
                        type="tel"
                        autoComplete="tel"
                        placeholder={t('public.checkout.phonePlaceholder')}
                        value={phone}
                        onChange={(event) => setPhone(event.target.value)}
                      />
                    </div>
                  </div>
                </>
              ) : null}

              <Separator />

              <label
                htmlFor="checkout-marketing-consent"
                className="flex min-h-10 cursor-pointer items-start gap-2.5 text-sm leading-snug text-foreground"
              >
                <input
                  id="checkout-marketing-consent"
                  name="marketingConsent"
                  type="checkbox"
                  className="mt-0.5 size-4 shrink-0 rounded border-input accent-primary"
                  checked={marketingConsent}
                  onChange={(event) => setMarketingConsent(event.target.checked)}
                />
                <span>{t('public.checkout.marketingConsent')}</span>
              </label>

              <Button
                type="submit"
                size="lg"
                className="w-full tabular-nums"
                disabled={submitting || !selectedPrice}
              >
                {submitting ? (
                  <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                ) : null}
                <span>{submitLabel}</span>
                {!submitting && !isFreeSubmission ? (
                  <ArrowRight className="size-4" aria-hidden="true" />
                ) : null}
              </Button>
            </CardContent>
          </Card>
        </form>
      </div>
    </PublicLayout>
  );
}

export default Checkout;

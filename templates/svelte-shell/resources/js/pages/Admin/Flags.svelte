<script lang="ts">
  import { Link, router, useForm } from '@inertiajs/svelte';
  import {
    CircleAlert,
    CircleCheck,
    ExternalLink,
    Eye,
    Flag,
    FlaskConical,
    LoaderCircle,
    Pencil,
    Plus,
    Trash2,
    X,
  } from '@lucide/svelte';
  import Alert from '@/components/ui/Alert.svelte';
  import AlertDescription from '@/components/ui/AlertDescription.svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Dialog from '@/components/ui/Dialog.svelte';
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Select from '@/components/ui/Select.svelte';
  import Switch from '@/components/ui/Switch.svelte';
  import Table from '@/components/ui/Table.svelte';
  import Tabs from '@/components/ui/Tabs.svelte';
  import type { SelectOption, TabItem } from '@/components/ui';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { useShell } from '@/lib/shell.svelte';
  import { csrfHeaders } from '@/lib/webauthn';
  import type { AdminFlagsPageProps } from '@/types/admin';
  import type {
    CreateExperimentInput,
    CreateFlagInput,
    ExperimentDto,
    ExperimentResultsDto,
    ExperimentStatus,
    ExperimentVariant,
    FeatureFlagDto,
    FlagScopeType,
    UpdateExperimentInput,
    UpdateFlagInput,
    UpsertFlagRuleInput,
  } from '@/types/flags';

  type BadgeVariant =
    | 'default'
    | 'secondary'
    | 'destructive'
    | 'outline'
    | 'success'
    | 'warning'
    | 'info';
  type DialogMode = 'create' | 'edit';

  interface VariantDraft {
    key: string;
    label: string;
    weight: string;
  }

  const TEXTAREA_CLASS =
    'flex min-h-20 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 md:text-sm';

  let { flags = [], experiments = [] }: AdminFlagsPageProps = $props();

  const shell = useShell();
  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;
  const formatNumber = i18n.formatNumber;

  const canManage = $derived(shell.hasPermission('admin.flags.manage'));
  let activeTab = $state<string>('flags');
  let notice = $state('');
  let noticeVariant = $state<'success' | 'destructive'>('success');

  const tabs = $derived<TabItem[]>([
    { value: 'flags', label: t('admin.flags.tabs.flags') },
    { value: 'experiments', label: t('admin.flags.tabs.experiments') },
  ]);

  const scopeOptions = $derived<SelectOption[]>([
    { value: 'global', label: t('admin.scope.global') },
    { value: 'account', label: t('admin.scope.account') },
    { value: 'user', label: t('admin.scope.user') },
  ]);

  const statusOptions = $derived<SelectOption[]>([
    { value: 'draft', label: t('admin.status.draft') },
    { value: 'running', label: t('admin.status.running') },
    { value: 'paused', label: t('admin.status.paused') },
    { value: 'completed', label: t('admin.status.completed') },
  ]);

  // -------------------------------------------------------------------------
  // Flags
  // -------------------------------------------------------------------------

  let flagDialogOpen = $state(false);
  let flagDialogMode = $state<DialogMode>('create');
  let editingFlagKey = $state<string | null>(null);
  let flagError = $state('');
  const flagForm = useForm({
    flagKey: '',
    name: '',
    description: '',
    enabled: false,
    rolloutPercentage: '0',
    salt: '',
  });

  let flagDeleteOpen = $state(false);
  let flagDeleteTarget = $state<FeatureFlagDto | null>(null);
  let flagDeleteError = $state('');
  const flagDeleteForm = useForm({});

  function showNotice(message: string, variant: 'success' | 'destructive' = 'success'): void {
    notice = message;
    noticeVariant = variant;
  }

  function openCreateFlag(): void {
    flagDialogMode = 'create';
    editingFlagKey = null;
    flagError = '';
    flagForm.clearErrors();
    flagForm.flagKey = '';
    flagForm.name = '';
    flagForm.description = '';
    flagForm.enabled = false;
    flagForm.rolloutPercentage = '0';
    flagForm.salt = '';
    flagDialogOpen = true;
  }

  function openEditFlag(flag: FeatureFlagDto): void {
    flagDialogMode = 'edit';
    editingFlagKey = flag.flagKey;
    flagError = '';
    flagForm.clearErrors();
    flagForm.flagKey = flag.flagKey;
    flagForm.name = flag.name;
    flagForm.description = flag.description ?? '';
    flagForm.enabled = flag.enabled;
    flagForm.rolloutPercentage = String(flag.rolloutPercentage);
    flagForm.salt = flag.salt;
    flagDialogOpen = true;
  }

  function submitFlag(): void {
    flagError = '';
    const key = flagForm.flagKey.trim();
    if (flagDialogMode === 'create' && key === '') {
      flagError = t('admin.flags.flagInvalid');
      return;
    }
    const name = flagForm.name.trim();
    const rollout = Number(flagForm.rolloutPercentage);
    if (name === '' || !Number.isInteger(rollout) || rollout < 0 || rollout > 100) {
      flagError = t('admin.flags.flagInvalid');
      return;
    }
    const description = flagForm.description.trim();
    const salt = flagForm.salt.trim();

    if (flagDialogMode === 'create') {
      const payload: CreateFlagInput = {
        flagKey: key,
        name,
        description: description === '' ? null : description,
        enabled: flagForm.enabled,
        rolloutPercentage: rollout,
        salt: salt === '' ? null : salt,
      };
      flagForm
        .transform(() => payload)
        .post('/admin/flags', {
          preserveScroll: true,
          onSuccess: () => {
            flagDialogOpen = false;
            showNotice(t('admin.flags.flagSaved'));
          },
          onError: () => {
            flagError = t('admin.error');
          },
        });
      return;
    }

    const editingKey = editingFlagKey;
    if (editingKey === null) {
      return;
    }
    const payload: UpdateFlagInput = {
      name,
      description,
      enabled: flagForm.enabled,
      rolloutPercentage: rollout,
      salt: salt === '' ? null : salt,
    };
    flagForm
      .transform(() => payload)
      .put(`/admin/flags/${encodeURIComponent(editingKey)}`, {
        preserveScroll: true,
        onSuccess: () => {
          flagDialogOpen = false;
          showNotice(t('admin.flags.flagSaved'));
        },
        onError: () => {
          flagError = t('admin.error');
        },
      });
  }

  function askDeleteFlag(flag: FeatureFlagDto): void {
    flagDeleteError = '';
    flagDeleteTarget = flag;
    flagDeleteOpen = true;
  }

  function confirmDeleteFlag(): void {
    const target = flagDeleteTarget;
    if (!target) {
      return;
    }
    flagDeleteError = '';
    flagDeleteForm.delete(`/admin/flags/${encodeURIComponent(target.flagKey)}`, {
      preserveScroll: true,
      onSuccess: () => {
        flagDeleteOpen = false;
        if (rulesKey === target.flagKey) {
          rulesOpen = false;
          rulesKey = null;
        }
        showNotice(t('admin.flags.flagDeleted'));
      },
      onError: () => {
        flagDeleteError = t('admin.error');
      },
    });
  }

  // -------------------------------------------------------------------------
  // Flag rules
  // -------------------------------------------------------------------------

  let rulesOpen = $state(false);
  let rulesKey = $state<string | null>(null);
  let ruleError = $state('');
  let ruleSuccess = $state('');
  let removingRuleId = $state<string | null>(null);

  const ruleForm = useForm({
    scopeType: 'global',
    scopeId: '',
    enabled: true,
    rolloutPercentage: '',
  });
  const ruleDeleteForm = useForm({});

  const activeRulesFlag = $derived<FeatureFlagDto | null>(
    flags.find((flag) => flag.flagKey === rulesKey) ?? null,
  );

  function openRules(flag: FeatureFlagDto): void {
    rulesKey = flag.flagKey;
    ruleError = '';
    ruleSuccess = '';
    removingRuleId = null;
    ruleForm.clearErrors();
    ruleForm.scopeType = 'global';
    ruleForm.scopeId = '';
    ruleForm.enabled = true;
    ruleForm.rolloutPercentage = '';
    rulesOpen = true;
  }

  function submitRule(): void {
    const flagKey = rulesKey;
    if (flagKey === null) {
      return;
    }
    ruleError = '';
    ruleSuccess = '';
    const scopeType = ruleForm.scopeType as FlagScopeType;
    const scopeId = scopeType === 'global' ? null : ruleForm.scopeId.trim();
    if (scopeType !== 'global' && (scopeId === null || scopeId === '')) {
      ruleError = t('admin.flags.ruleScopeIdRequired');
      return;
    }
    const rawRollout = ruleForm.rolloutPercentage.trim();
    let rolloutPercentage: number | null = null;
    if (rawRollout !== '') {
      const parsed = Number(rawRollout);
      if (!Number.isInteger(parsed) || parsed < 0 || parsed > 100) {
        ruleError = t('admin.flags.ruleRolloutInvalid');
        return;
      }
      rolloutPercentage = parsed;
    }
    const payload: UpsertFlagRuleInput = {
      scopeType,
      scopeId,
      enabled: ruleForm.enabled,
      rolloutPercentage,
    };
    ruleForm
      .transform(() => payload)
      .post(`/admin/flags/${encodeURIComponent(flagKey)}/rules`, {
        preserveScroll: true,
        preserveState: true,
        onSuccess: () => {
          ruleForm.scopeId = '';
          ruleForm.rolloutPercentage = '';
          removingRuleId = null;
          ruleSuccess = t('admin.flags.ruleAdded');
        },
        onError: () => {
          ruleError = t('admin.error');
        },
      });
  }

  function askRemoveRule(ruleId: string): void {
    ruleError = '';
    ruleSuccess = '';
    removingRuleId = ruleId;
  }

  function cancelRemoveRule(): void {
    removingRuleId = null;
  }

  function confirmRemoveRule(flagKey: string, ruleId: string): void {
    ruleError = '';
    ruleSuccess = '';
    ruleDeleteForm.delete(
      `/admin/flags/${encodeURIComponent(flagKey)}/rules/${encodeURIComponent(ruleId)}`,
      {
        preserveScroll: true,
        preserveState: true,
        onSuccess: () => {
          removingRuleId = null;
          ruleSuccess = t('admin.flags.ruleRemoved');
        },
        onError: () => {
          ruleError = t('admin.error');
        },
      },
    );
  }

  // -------------------------------------------------------------------------
  // Experiments
  // -------------------------------------------------------------------------

  let experimentDialogOpen = $state(false);
  let experimentDialogMode = $state<DialogMode>('create');
  let editingExperimentKey = $state<string | null>(null);
  let experimentError = $state('');
  let variantDrafts = $state<VariantDraft[]>([]);
  const experimentForm = useForm({
    experimentKey: '',
    name: '',
    description: '',
    status: 'draft',
    trafficPercentage: '100',
    salt: '',
  });

  let experimentDeleteOpen = $state(false);
  let experimentDeleteTarget = $state<ExperimentDto | null>(null);
  let experimentDeleteError = $state('');
  const experimentDeleteForm = useForm({});

  function openCreateExperiment(): void {
    experimentDialogMode = 'create';
    editingExperimentKey = null;
    experimentError = '';
    experimentForm.clearErrors();
    experimentForm.experimentKey = '';
    experimentForm.name = '';
    experimentForm.description = '';
    experimentForm.status = 'draft';
    experimentForm.trafficPercentage = '100';
    experimentForm.salt = '';
    variantDrafts = [
      { key: 'control', label: t('admin.flags.defaultVariantControl'), weight: '1' },
      { key: 'treatment', label: t('admin.flags.defaultVariantTreatment'), weight: '1' },
    ];
    experimentDialogOpen = true;
  }

  function openEditExperiment(experiment: ExperimentDto): void {
    experimentDialogMode = 'edit';
    editingExperimentKey = experiment.experimentKey;
    experimentError = '';
    experimentForm.clearErrors();
    experimentForm.experimentKey = experiment.experimentKey;
    experimentForm.name = experiment.name;
    experimentForm.description = experiment.description ?? '';
    experimentForm.status = experiment.status;
    experimentForm.trafficPercentage = String(experiment.trafficPercentage);
    experimentForm.salt = experiment.salt;
    const drafts = experiment.variants.map((variant) => ({
      key: variant.key,
      label: variant.label,
      weight: String(variant.weight),
    }));
    variantDrafts = drafts.length > 0 ? drafts : [{ key: '', label: '', weight: '1' }];
    experimentDialogOpen = true;
  }

  function addVariant(): void {
    variantDrafts = [...variantDrafts, { key: '', label: '', weight: '1' }];
  }

  function removeVariant(index: number): void {
    if (variantDrafts.length <= 1) {
      return;
    }
    variantDrafts = variantDrafts.filter((_, position) => position !== index);
  }

  function submitExperiment(): void {
    experimentError = '';
    const variants: ExperimentVariant[] = [];
    for (const draft of variantDrafts) {
      const key = draft.key.trim();
      const label = draft.label.trim();
      const weight = Number(draft.weight);
      if (key === '' || label === '' || !Number.isInteger(weight) || weight < 0) {
        experimentError = t('admin.flags.variantInvalid');
        return;
      }
      variants.push({ key, label, weight });
    }
    if (variants.length === 0) {
      experimentError = t('admin.flags.experimentInvalid');
      return;
    }
    const experimentKey = experimentForm.experimentKey.trim();
    const name = experimentForm.name.trim();
    const traffic = Number(experimentForm.trafficPercentage);
    if (
      name === '' ||
      (experimentDialogMode === 'create' && experimentKey === '') ||
      !Number.isInteger(traffic) ||
      traffic < 0 ||
      traffic > 100
    ) {
      experimentError = t('admin.flags.experimentInvalid');
      return;
    }
    const description = experimentForm.description.trim();
    const salt = experimentForm.salt.trim();
    const status = experimentForm.status as ExperimentStatus;

    if (experimentDialogMode === 'create') {
      const payload: CreateExperimentInput = {
        experimentKey,
        name,
        description: description === '' ? null : description,
        status,
        variants,
        trafficPercentage: traffic,
        salt: salt === '' ? null : salt,
      };
      experimentForm
        .transform(() => payload)
        .post('/admin/experiments', {
          preserveScroll: true,
          onSuccess: () => {
            experimentDialogOpen = false;
            showNotice(t('admin.flags.experimentSaved'));
          },
          onError: () => {
            experimentError = t('admin.error');
          },
        });
      return;
    }

    const editingKey = editingExperimentKey;
    if (editingKey === null) {
      return;
    }
    const payload: UpdateExperimentInput = {
      name,
      description,
      status,
      variants,
      trafficPercentage: traffic,
      salt: salt === '' ? null : salt,
    };
    experimentForm
      .transform(() => payload)
      .put(`/admin/experiments/${encodeURIComponent(editingKey)}`, {
        preserveScroll: true,
        onSuccess: () => {
          experimentDialogOpen = false;
          showNotice(t('admin.flags.experimentSaved'));
        },
        onError: () => {
          experimentError = t('admin.error');
        },
      });
  }

  function askDeleteExperiment(experiment: ExperimentDto): void {
    experimentDeleteError = '';
    experimentDeleteTarget = experiment;
    experimentDeleteOpen = true;
  }

  function confirmDeleteExperiment(): void {
    const target = experimentDeleteTarget;
    if (!target) {
      return;
    }
    experimentDeleteError = '';
    experimentDeleteForm.delete(`/admin/experiments/${encodeURIComponent(target.experimentKey)}`, {
      preserveScroll: true,
      onSuccess: () => {
        experimentDeleteOpen = false;
        showNotice(t('admin.flags.experimentDeleted'));
      },
      onError: () => {
        experimentDeleteError = t('admin.error');
      },
    });
  }

  // -------------------------------------------------------------------------
  // Experiment results inspector
  // -------------------------------------------------------------------------

  let resultsOpen = $state(false);
  let resultsKey = $state<string | null>(null);
  let resultsData = $state<ExperimentResultsDto | null>(null);
  let resultsLoading = $state(false);
  let resultsFailed = $state(false);
  let resultsRequestId = 0;

  function isExperimentResults(value: unknown): value is ExperimentResultsDto {
    if (typeof value !== 'object' || value === null) {
      return false;
    }
    const candidate = value as Partial<ExperimentResultsDto>;
    return (
      typeof candidate.experimentKey === 'string' &&
      typeof candidate.status === 'string' &&
      typeof candidate.totalUniqueExposures === 'number' &&
      typeof candidate.totalExposures === 'number' &&
      Array.isArray(candidate.variants)
    );
  }

  async function openResults(experimentKey: string): Promise<void> {
    resultsRequestId += 1;
    const requestId = resultsRequestId;
    resultsKey = experimentKey;
    resultsOpen = true;
    resultsData = null;
    resultsFailed = false;
    resultsLoading = true;
    try {
      const response = await fetch(`/admin/experiments/${encodeURIComponent(experimentKey)}/results`, {
        headers: { Accept: 'application/json' },
        credentials: 'same-origin',
      });
      if (!response.ok) {
        throw new Error(`HTTP ${response.status}`);
      }
      const payload: unknown = await response.json();
      if (!isExperimentResults(payload)) {
        throw new Error('invalid payload');
      }
      if (requestId === resultsRequestId) {
        resultsData = payload;
      }
    } catch {
      if (requestId === resultsRequestId) {
        resultsFailed = true;
      }
    } finally {
      if (requestId === resultsRequestId) {
        resultsLoading = false;
      }
    }
  }

  const hasResultsData = $derived.by<boolean>(() => {
    const data = resultsData;
    if (!data) {
      return false;
    }
    return data.totalExposures > 0 || data.variants.some((variant) => variant.outcomes.length > 0);
  });

  // -------------------------------------------------------------------------
  // Labels and formatting
  // -------------------------------------------------------------------------

  function statusLabel(status: string): string {
    const key = `admin.status.${status}`;
    const label = t(key);
    return label === key ? status.replace(/_/g, ' ') : label;
  }

  function experimentStatusVariant(status: ExperimentStatus): BadgeVariant {
    switch (status) {
      case 'running':
        return 'info';
      case 'paused':
        return 'warning';
      case 'completed':
        return 'success';
      case 'draft':
        return 'outline';
    }
  }

  function scopeLabel(scope: FlagScopeType): string {
    return t(`admin.scope.${scope}`);
  }

  function variantsLabel(variants: ExperimentVariant[]): string {
    return variants.map((variant) => `${variant.key} (${variant.weight})`).join(', ');
  }

  function formatPercent(rate: number): string {
    return formatNumber(rate, { style: 'percent', maximumFractionDigits: 1 });
  }

  function formatMetric(value: number | null): string {
    return value === null ? t('admin.dash') : formatNumber(value, { maximumFractionDigits: 2 });
  }

  // -------------------------------------------------------------------------
  // Inline toggle
  // -------------------------------------------------------------------------

  let togglingFlagKey = $state<string | null>(null);

  function toggleFlag(flag: FeatureFlagDto, nextEnabled: boolean): void {
    if (!canManage || togglingFlagKey !== null) {
      return;
    }
    togglingFlagKey = flag.flagKey;
    const payload: UpdateFlagInput = {
      name: flag.name,
      description: flag.description,
      enabled: nextEnabled,
      rolloutPercentage: flag.rolloutPercentage,
      salt: flag.salt,
    };
    router.put(`/admin/flags/${encodeURIComponent(flag.flagKey)}`, payload, {
      preserveScroll: true,
      onSuccess: () => {
        showNotice(t('admin.flags.toggleSuccess'));
      },
      onError: () => {
        showNotice(t('admin.flags.toggleError'), 'destructive');
      },
      onFinish: () => {
        togglingFlagKey = null;
      },
    });
  }

  // -------------------------------------------------------------------------
  // Live simulator
  // -------------------------------------------------------------------------

  interface SimulatorScreen {
    flagKey: string;
    href: string;
    labelKey: string;
  }

  interface SimulatorResult {
    enabled: boolean | null;
    reason: string | null;
    bucket: string | null;
    rolloutPercentage: number | null;
    matchedRuleScope: string | null;
  }

  const SIMULATOR_FALLBACK_KEYS = ['dashboard.new_metrics', 'billing.pix_auto'];

  const simulatorScreens: SimulatorScreen[] = [
    {
      flagKey: 'dashboard.new_metrics',
      href: '/dashboard',
      labelKey: 'admin.flags.simulator.screenDashboard',
    },
    {
      flagKey: 'billing.pix_auto',
      href: '/billing/plans',
      labelKey: 'admin.flags.simulator.screenPixAuto',
    },
    {
      flagKey: 'pricing_cta_copy',
      href: '/billing/plans',
      labelKey: 'admin.flags.simulator.screenPricingCta',
    },
  ];

  const simulatorOptions = $derived<SelectOption[]>(
    [...new Set([...flags.map((flag) => flag.flagKey), ...SIMULATOR_FALLBACK_KEYS])].map(
      (key) => ({ value: key, label: key }),
    ),
  );

  let selectedSimulatorKey = $state<string>('');
  let simulatorLoading = $state(false);
  let simulatorError = $state('');
  let simulatorResult = $state<SimulatorResult | null>(null);

  function recordOf(value: unknown): Record<string, unknown> | null {
    return typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : null;
  }

  function stringOrNull(value: unknown): string | null {
    if (typeof value === 'string' && value !== '') {
      return value;
    }
    if (typeof value === 'number' && Number.isFinite(value)) {
      return String(value);
    }
    return null;
  }

  function numberOrNull(value: unknown): number | null {
    if (typeof value === 'number' && Number.isFinite(value)) {
      return value;
    }
    if (typeof value === 'string' && value.trim() !== '' && Number.isFinite(Number(value))) {
      return Number(value);
    }
    return null;
  }

  function parseSimulatorResult(payload: unknown): SimulatorResult | null {
    const root = recordOf(payload);
    if (!root) {
      return null;
    }
    const body = recordOf(root.result) ?? recordOf(root.data) ?? root;
    const enabledRaw = body.enabled ?? body.isEnabled ?? body.is_enabled;
    return {
      enabled: typeof enabledRaw === 'boolean' ? enabledRaw : null,
      reason: stringOrNull(body.reason),
      bucket: stringOrNull(body.bucket ?? body.bucketValue ?? body.bucket_value),
      rolloutPercentage: numberOrNull(body.rolloutPercentage ?? body.rollout_percentage),
      matchedRuleScope: stringOrNull(body.matchedRuleScope ?? body.matched_rule_scope),
    };
  }

  async function evaluateSimulatorFlag(): Promise<void> {
    const flagKey = selectedSimulatorKey;
    if (flagKey === '' || simulatorLoading) {
      return;
    }
    simulatorLoading = true;
    simulatorError = '';
    try {
      const response = await fetch('/admin/flags/evaluate', {
        method: 'POST',
        credentials: 'same-origin',
        headers: csrfHeaders(),
        body: JSON.stringify({ flagKey }),
      });
      const payload: unknown = await response.json().catch(() => null);
      const parsed = response.ok ? parseSimulatorResult(payload) : null;
      if (!parsed) {
        simulatorResult = null;
        simulatorError = t('admin.flags.simulator.evaluateError');
        return;
      }
      simulatorResult = parsed;
    } catch {
      simulatorResult = null;
      simulatorError = t('admin.flags.simulator.evaluateError');
    } finally {
      simulatorLoading = false;
    }
  }
</script>

<svelte:head>
  <title>{t('admin.flags.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{t('admin.flags.title')}</h1>
        <p class="text-sm text-muted-foreground">{t('admin.flags.description')}</p>
      </div>
      {#if canManage}
        <div class="flex flex-wrap items-center gap-2">
          <Button onclick={openCreateFlag}>
            <Plus class="size-4" aria-hidden="true" />
            {t('admin.flags.createFlag')}
          </Button>
          <Button variant="outline" onclick={openCreateExperiment}>
            <Plus class="size-4" aria-hidden="true" />
            {t('admin.flags.createExperiment')}
          </Button>
        </div>
      {/if}
    </header>

    {#if !canManage}
      <p class="text-sm text-muted-foreground">
        {t('admin.flags.manageDenied')}
      </p>
    {/if}

    {#if notice}
      <div role={noticeVariant === 'destructive' ? 'alert' : 'status'}>
        <Alert variant={noticeVariant}>
          {#if noticeVariant === 'destructive'}
            <CircleAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
          {:else}
            <CircleCheck class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
          {/if}
          <AlertDescription class="flex-1 text-foreground/90">{notice}</AlertDescription>
          <Button
            variant="ghost"
            size="sm"
            aria-label={t('admin.close')}
            onclick={() => {
              notice = '';
            }}
          >
            <X class="size-4" aria-hidden="true" />
          </Button>
        </Alert>
      </div>
    {/if}

    <!-- Live demo and simulator -->
    <Card>
      <CardHeader>
        <CardTitle as="h2" class="flex items-center gap-2">
          <FlaskConical class="size-4 text-muted-foreground" aria-hidden="true" />
          {t('admin.flags.simulator.title')}
        </CardTitle>
        <CardDescription>{t('admin.flags.simulator.description')}</CardDescription>
      </CardHeader>

      <CardContent class="grid gap-4">
        <section class="grid gap-2" aria-labelledby="flag-live-screens-heading">
          <h3
            id="flag-live-screens-heading"
            class="text-xs font-semibold uppercase tracking-wide text-muted-foreground"
          >
            {t('admin.flags.simulator.liveScreensHeading')}
          </h3>
          <ul class="grid gap-2 md:grid-cols-3">
            {#each simulatorScreens as screen (`${screen.flagKey}:${screen.href}`)}
              <li class="grid gap-1 rounded-lg border border-border p-3">
                <code class="whitespace-nowrap font-mono text-xs text-foreground">
                  {screen.flagKey}
                </code>
                <p class="text-sm text-muted-foreground">{t(screen.labelKey)}</p>
                <Link
                  href={screen.href}
                  class="inline-flex min-h-10 items-center gap-1 rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                >
                  <ExternalLink class="size-3.5 shrink-0" aria-hidden="true" />
                  {t('admin.flags.simulator.openScreen')}
                  <span class="sr-only">{t(screen.labelKey)}</span>
                </Link>
              </li>
            {/each}
          </ul>
        </section>

        <section class="grid gap-3 rounded-lg border border-border p-4">
          <div class="grid gap-2 sm:max-w-sm">
            <Label for="flag-simulator-key">{t('admin.flags.simulator.flagLabel')}</Label>
            <Select
              id="flag-simulator-key"
              bind:value={selectedSimulatorKey}
              options={simulatorOptions}
              placeholder={t('admin.flags.simulator.flagPlaceholder')}
              disabled={simulatorLoading}
            />
          </div>

          <div class="flex flex-wrap items-center gap-2">
            <Button
              disabled={simulatorLoading || selectedSimulatorKey === ''}
              onclick={() => {
                void evaluateSimulatorFlag();
              }}
            >
              {#if simulatorLoading}
                <LoaderCircle class="size-4 shrink-0 animate-spin" aria-hidden="true" />
              {/if}
              {simulatorLoading
                ? t('admin.flags.simulator.evaluating')
                : t('admin.flags.simulator.evaluateAction')}
            </Button>
            {#if flags.length === 0}
              <p class="text-sm text-muted-foreground">
                {t('admin.flags.simulator.noFlags')}
              </p>
            {/if}
          </div>

          <div role="status" aria-live="polite" class="grid gap-2 text-sm">
            {#if simulatorError}
              <p class="font-medium text-destructive">{simulatorError}</p>
            {:else if !simulatorResult}
              <p class="text-muted-foreground">
                {t('admin.flags.simulator.resultNone')}
              </p>
            {:else}
              <div class="flex flex-wrap items-center gap-2">
                <Badge
                  variant={simulatorResult.enabled === null
                    ? 'outline'
                    : simulatorResult.enabled
                      ? 'success'
                      : 'outline'}
                >
                  {simulatorResult.enabled === null
                    ? t('admin.dash')
                    : simulatorResult.enabled
                      ? t('admin.flags.simulator.resultEnabled')
                      : t('admin.flags.simulator.resultDisabled')}
                </Badge>
              </div>
              <dl class="grid gap-1 sm:grid-cols-2">
                <div class="flex items-baseline justify-between gap-2">
                  <dt class="text-muted-foreground">
                    {t('admin.flags.simulator.resultReason')}
                  </dt>
                  <dd class="font-medium tabular-nums">
                    {simulatorResult.reason ?? t('admin.dash')}
                  </dd>
                </div>
                <div class="flex items-baseline justify-between gap-2">
                  <dt class="text-muted-foreground">
                    {t('admin.flags.simulator.resultBucket')}
                  </dt>
                  <dd class="font-medium tabular-nums">
                    {simulatorResult.bucket ?? t('admin.dash')}
                  </dd>
                </div>
                <div class="flex items-baseline justify-between gap-2">
                  <dt class="text-muted-foreground">
                    {t('admin.flags.simulator.resultRollout')}
                  </dt>
                  <dd class="font-medium tabular-nums">
                    {simulatorResult.rolloutPercentage === null
                      ? t('admin.dash')
                      : `${formatNumber(simulatorResult.rolloutPercentage)}%`}
                  </dd>
                </div>
                <div class="flex items-baseline justify-between gap-2">
                  <dt class="text-muted-foreground">
                    {t('admin.flags.simulator.resultScope')}
                  </dt>
                  <dd class="font-medium tabular-nums">
                    {simulatorResult.matchedRuleScope ?? t('admin.dash')}
                  </dd>
                </div>
              </dl>
            {/if}
          </div>
        </section>
      </CardContent>
    </Card>

    <Tabs bind:value={activeTab} tabs={tabs}>
      {#snippet panel(tabValue)}
        {#if tabValue === 'flags'}
          <Card>
            <CardHeader>
              <CardTitle as="h2" class="flex items-center gap-2">
                <Flag class="size-4 text-muted-foreground" aria-hidden="true" />
                {t('admin.flags.captionFlags')}
              </CardTitle>
              <CardDescription class="tabular-nums">
                {t('admin.pagination.total', { total: formatNumber(flags.length) })}
              </CardDescription>
            </CardHeader>

            <CardContent>
              {#if flags.length === 0}
                <div
                  class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
                >
                  <Flag class="size-6 text-muted-foreground" aria-hidden="true" />
                  <p class="text-sm font-medium">{t('admin.flags.emptyFlags')}</p>
                  <p class="text-sm text-muted-foreground">{t('admin.flags.emptyFlagsHint')}</p>
                </div>
              {:else}
                <Table caption={t('admin.flags.captionFlags')}>
                  <thead>
                    <tr>
                      <th scope="col" class="whitespace-nowrap">{t('admin.flags.key')}</th>
                      <th scope="col">{t('admin.flags.name')}</th>
                      <th scope="col" class="whitespace-nowrap">{t('admin.flags.enabled')}</th>
                      <th scope="col">
                        <span class="block whitespace-nowrap text-end">
                          {t('admin.flags.rollout')}
                        </span>
                      </th>
                      <th scope="col">
                        <span class="block text-end">{t('admin.flags.rulesCount')}</span>
                      </th>
                      <th scope="col">{t('admin.flags.updatedAt')}</th>
                      <th scope="col"><span class="sr-only">{t('common.actions')}</span></th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each flags as flag (flag.id)}
                      <tr>
                        <td class="whitespace-nowrap">
                          <code class="whitespace-nowrap font-mono text-xs">{flag.flagKey}</code>
                        </td>
                        <td>
                          <div class="grid gap-0.5">
                            <span class="font-medium">{flag.name}</span>
                            {#if flag.description}
                              <span
                                class="line-clamp-1 max-w-xs text-xs text-muted-foreground"
                              >
                                {flag.description}
                              </span>
                            {/if}
                          </div>
                        </td>
                        <td class="whitespace-nowrap">
                          <div class="flex flex-nowrap items-center gap-2">
                            <Switch
                              checked={flag.enabled}
                              disabled={!canManage || togglingFlagKey === flag.flagKey}
                              ariaLabel={t('admin.flags.toggleAria', { key: flag.flagKey })}
                              onCheckedChange={(value) => toggleFlag(flag, Boolean(value))}
                            />
                            <Badge variant={flag.enabled ? 'success' : 'outline'}>
                              {flag.enabled
                                ? t('admin.flags.enabled')
                                : t('admin.flags.disabled')}
                            </Badge>
                          </div>
                        </td>
                        <td class="text-end tabular-nums">
                          {formatNumber(flag.rolloutPercentage)}%
                        </td>
                        <td class="text-end tabular-nums">{formatNumber(flag.rules.length)}</td>
                        <td class="whitespace-nowrap tabular-nums">
                          {formatDate(flag.updatedAt) || t('admin.dash')}
                        </td>
                        <td>
                          <div
                            class="flex flex-nowrap items-center justify-end gap-1.5 whitespace-nowrap"
                          >
                            <Button variant="outline" size="sm" onclick={() => openRules(flag)}>
                              {t('admin.actions.rules')}
                              <span class="sr-only">{flag.flagKey}</span>
                            </Button>
                            {#if canManage}
                              <Button
                                variant="ghost"
                                size="sm"
                                onclick={() => openEditFlag(flag)}
                              >
                                <Pencil class="size-4" aria-hidden="true" />
                                {t('admin.actions.edit')}
                                <span class="sr-only">{flag.flagKey}</span>
                              </Button>
                              <Button
                                variant="ghost"
                                size="sm"
                                onclick={() => askDeleteFlag(flag)}
                              >
                                <Trash2 class="size-4" aria-hidden="true" />
                                {t('admin.actions.delete')}
                                <span class="sr-only">{flag.flagKey}</span>
                              </Button>
                            {/if}
                          </div>
                        </td>
                      </tr>
                    {/each}
                  </tbody>
                </Table>
              {/if}
            </CardContent>
          </Card>
        {:else if tabValue === 'experiments'}
          <Card>
            <CardHeader>
              <CardTitle as="h2" class="flex items-center gap-2">
                <FlaskConical class="size-4 text-muted-foreground" aria-hidden="true" />
                {t('admin.flags.captionExperiments')}
              </CardTitle>
              <CardDescription class="tabular-nums">
                {t('admin.pagination.total', { total: formatNumber(experiments.length) })}
              </CardDescription>
            </CardHeader>

            <CardContent>
              {#if experiments.length === 0}
                <div
                  class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
                >
                  <FlaskConical class="size-6 text-muted-foreground" aria-hidden="true" />
                  <p class="text-sm font-medium">{t('admin.flags.emptyExperiments')}</p>
                  <p class="text-sm text-muted-foreground">
                    {t('admin.flags.emptyExperimentsHint')}
                  </p>
                </div>
              {:else}
                <Table caption={t('admin.flags.captionExperiments')}>
                  <thead>
                    <tr>
                      <th scope="col" class="whitespace-nowrap">{t('admin.flags.key')}</th>
                      <th scope="col">{t('admin.flags.name')}</th>
                      <th scope="col" class="whitespace-nowrap">{t('admin.flags.status')}</th>
                      <th scope="col">
                        <span class="block text-end">{t('admin.flags.traffic')}</span>
                      </th>
                      <th scope="col">{t('admin.flags.variants')}</th>
                      <th scope="col">{t('admin.flags.updatedAt')}</th>
                      <th scope="col"><span class="sr-only">{t('common.actions')}</span></th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each experiments as experiment (experiment.id)}
                      <tr>
                        <td class="whitespace-nowrap">
                          <code class="whitespace-nowrap font-mono text-xs">
                            {experiment.experimentKey}
                          </code>
                        </td>
                        <td>
                          <div class="grid gap-0.5">
                            <span class="font-medium">{experiment.name}</span>
                            {#if experiment.description}
                              <span
                                class="line-clamp-1 max-w-xs text-xs text-muted-foreground"
                              >
                                {experiment.description}
                              </span>
                            {/if}
                          </div>
                        </td>
                        <td>
                          <Badge variant={experimentStatusVariant(experiment.status)}>
                            {statusLabel(experiment.status)}
                          </Badge>
                        </td>
                        <td class="text-end tabular-nums">
                          {formatNumber(experiment.trafficPercentage)}%
                        </td>
                        <td>
                          <span class="text-xs text-muted-foreground">
                            {variantsLabel(experiment.variants)}
                          </span>
                        </td>
                        <td class="whitespace-nowrap tabular-nums">
                          {formatDate(experiment.updatedAt) || t('admin.dash')}
                        </td>
                        <td>
                          <div
                            class="flex flex-nowrap items-center justify-end gap-1.5 whitespace-nowrap"
                          >
                            <Button
                              variant="outline"
                              size="sm"
                              onclick={() => {
                                void openResults(experiment.experimentKey);
                              }}
                            >
                              <Eye class="size-4" aria-hidden="true" />
                              {t('admin.actions.results')}
                              <span class="sr-only">{experiment.experimentKey}</span>
                            </Button>
                            {#if canManage}
                              <Button
                                variant="ghost"
                                size="sm"
                                onclick={() => openEditExperiment(experiment)}
                              >
                                <Pencil class="size-4" aria-hidden="true" />
                                {t('admin.actions.edit')}
                                <span class="sr-only">{experiment.experimentKey}</span>
                              </Button>
                              <Button
                                variant="ghost"
                                size="sm"
                                onclick={() => askDeleteExperiment(experiment)}
                              >
                                <Trash2 class="size-4" aria-hidden="true" />
                                {t('admin.actions.delete')}
                                <span class="sr-only">{experiment.experimentKey}</span>
                              </Button>
                            {/if}
                          </div>
                        </td>
                      </tr>
                    {/each}
                  </tbody>
                </Table>
              {/if}
            </CardContent>
          </Card>
        {/if}
      {/snippet}
    </Tabs>

    <!-- Flag create / edit dialog -->
    <Dialog
      bind:open={flagDialogOpen}
      title={flagDialogMode === 'create'
        ? t('admin.flags.createFlag')
        : t('admin.flags.editFlag')}
      description={flagDialogMode === 'create'
        ? t('admin.flags.createFlagDescription')
        : t('admin.flags.editFlagDescription')}
    >
      <form
        class="grid gap-3"
        novalidate
        onsubmit={(event) => {
          event.preventDefault();
          submitFlag();
        }}
      >
        {#if flagDialogMode === 'create'}
          <div class="grid gap-2">
            <Label for="flag-key">{t('admin.flags.key')}</Label>
            <Input
              id="flag-key"
              bind:value={flagForm.flagKey}
              type="text"
              name="flagKey"
              class="font-mono"
              autocomplete="off"
              spellcheck="false"
              required
            />
            <p class="text-xs text-muted-foreground">{t('admin.flags.flagKeyHint')}</p>
          </div>
        {:else}
          <div class="grid gap-1">
            <span class="text-sm font-medium">{t('admin.flags.key')}</span>
            <code class="break-all font-mono text-xs">{flagForm.flagKey}</code>
          </div>
        {/if}

        <div class="grid gap-2">
          <Label for="flag-name">{t('admin.flags.name')}</Label>
          <Input
            id="flag-name"
            bind:value={flagForm.name}
            type="text"
            name="name"
            autocomplete="off"
            required
          />
        </div>

        <div class="grid gap-2">
          <Label for="flag-description">{t('admin.flags.descriptionLabel')}</Label>
          <textarea
            id="flag-description"
            bind:value={flagForm.description}
            name="description"
            rows="2"
            placeholder={t('admin.flags.descriptionOptional')}
            class={TEXTAREA_CLASS}
          ></textarea>
        </div>

        <div class="flex items-center gap-3">
          <Switch id="flag-enabled" bind:checked={flagForm.enabled} />
          <Label for="flag-enabled">{t('admin.flags.enabled')}</Label>
        </div>

        <div class="grid gap-2">
          <Label for="flag-rollout">{t('admin.flags.rollout')}</Label>
          <Input
            id="flag-rollout"
            bind:value={flagForm.rolloutPercentage}
            type="number"
            name="rolloutPercentage"
            min="0"
            max="100"
            step="1"
            inputmode="numeric"
            placeholder={t('admin.flags.rolloutHint')}
          />
        </div>

        <div class="grid gap-2">
          <Label for="flag-salt">{t('admin.flags.salt')}</Label>
          <Input
            id="flag-salt"
            bind:value={flagForm.salt}
            type="text"
            name="salt"
            class="font-mono"
            autocomplete="off"
            spellcheck="false"
            placeholder={t('admin.flags.saltOptional')}
          />
        </div>

        {#if flagError}
          <p class="text-sm font-medium text-destructive" role="alert">
            {flagError}
          </p>
        {/if}
      </form>
      {#snippet footer()}
        <Button
          variant="outline"
          onclick={() => {
            flagDialogOpen = false;
          }}
        >
          {t('common.cancel')}
        </Button>
        <Button disabled={flagForm.processing} onclick={submitFlag}>
          {flagForm.processing
            ? t('admin.working')
            : flagDialogMode === 'create'
              ? t('admin.actions.create')
              : t('admin.actions.save')}
        </Button>
      {/snippet}
    </Dialog>

    <!-- Flag delete dialog -->
    <Dialog
      bind:open={flagDeleteOpen}
      title={t('admin.flags.deleteFlag')}
      description={t('admin.flags.deleteFlag')}
    >
      <p class="text-sm text-muted-foreground">
        {t('admin.flags.deleteFlagConfirm', {
          key: flagDeleteTarget?.flagKey ?? '',
          count: flagDeleteTarget?.rules.length ?? 0,
        })}
      </p>
      {#if flagDeleteError}
        <p class="text-sm font-medium text-destructive" role="alert">
          {flagDeleteError}
        </p>
      {/if}
      {#snippet footer()}
        <Button
          variant="outline"
          onclick={() => {
            flagDeleteOpen = false;
          }}
        >
          {t('common.cancel')}
        </Button>
        <Button variant="destructive" disabled={flagDeleteForm.processing} onclick={confirmDeleteFlag}>
          {t('admin.actions.delete')}
        </Button>
      {/snippet}
    </Dialog>

    <!-- Flag rules dialog -->
    <Dialog
      bind:open={rulesOpen}
      title={t('admin.flags.rulesTitle')}
      description={activeRulesFlag
        ? t('admin.flags.rulesDescription', { key: activeRulesFlag.flagKey })
        : ''}
      class="w-[min(48rem,calc(100vw-2rem))]"
    >
      <div class="grid gap-4">
        {#if ruleSuccess}
          <p class="text-sm font-medium text-success" role="status">
            {ruleSuccess}
          </p>
        {/if}
        {#if ruleError}
          <p class="text-sm font-medium text-destructive" role="alert">
            {ruleError}
          </p>
        {/if}

        {#if activeRulesFlag}
          {#if activeRulesFlag.rules.length === 0}
            <p class="text-sm text-muted-foreground">
              {t('admin.flags.rulesEmpty')}
            </p>
          {:else}
            <Table caption={t('admin.flags.rulesCaption')}>
              <thead>
                <tr>
                  <th scope="col">{t('admin.flags.ruleScope')}</th>
                  <th scope="col">{t('admin.flags.ruleScopeId')}</th>
                  <th scope="col">{t('admin.flags.enabled')}</th>
                  <th scope="col">
                    <span class="block text-end">{t('admin.flags.ruleRollout')}</span>
                  </th>
                  {#if canManage}
                    <th scope="col"><span class="sr-only">{t('common.actions')}</span></th>
                  {/if}
                </tr>
              </thead>
              <tbody>
                {#each activeRulesFlag.rules as rule (rule.id)}
                  <tr>
                    <td>
                      <Badge variant="outline">{scopeLabel(rule.scopeType)}</Badge>
                    </td>
                    <td>
                      {#if rule.scopeId}
                        <code class="break-all font-mono text-xs">
                          {rule.scopeId}
                        </code>
                      {:else}
                        <span class="text-muted-foreground">{t('admin.dash')}</span>
                      {/if}
                    </td>
                    <td>
                      <Badge variant={rule.enabled ? 'success' : 'outline'}>
                        {rule.enabled ? t('admin.flags.enabled') : t('admin.flags.disabled')}
                      </Badge>
                    </td>
                    <td class="text-end tabular-nums">
                      {rule.rolloutPercentage === null
                        ? t('admin.dash')
                        : `${formatNumber(rule.rolloutPercentage)}%`}
                    </td>
                    {#if canManage}
                      <td class="text-end">
                        {#if removingRuleId === rule.id}
                          <div class="flex flex-col items-end gap-1">
                            <p class="text-xs text-muted-foreground">
                              {t('admin.flags.ruleRemoveConfirm', {
                                scope: scopeLabel(rule.scopeType),
                              })}
                            </p>
                            <div class="flex flex-wrap justify-end gap-1">
                              <Button variant="outline" size="sm" onclick={cancelRemoveRule}>
                                {t('common.cancel')}
                              </Button>
                              <Button
                                variant="destructive"
                                size="sm"
                                disabled={ruleDeleteForm.processing}
                                onclick={() => confirmRemoveRule(activeRulesFlag.flagKey, rule.id)}
                              >
                                {t('common.remove')}
                              </Button>
                            </div>
                          </div>
                        {:else}
                          <Button variant="ghost" size="sm" onclick={() => askRemoveRule(rule.id)}>
                            <Trash2 class="size-4" aria-hidden="true" />
                            {t('admin.flags.ruleRemove')}
                            <span class="sr-only">{scopeLabel(rule.scopeType)}</span>
                          </Button>
                        {/if}
                      </td>
                    {/if}
                  </tr>
                {/each}
              </tbody>
            </Table>
          {/if}

          {#if canManage}
            <form
              class="grid gap-4 rounded-lg border border-border p-4"
              novalidate
              onsubmit={(event) => {
                event.preventDefault();
                submitRule();
              }}
            >
              <h3 class="text-sm font-semibold">{t('admin.flags.ruleAdd')}</h3>
              <div class="grid gap-4 sm:grid-cols-2">
                <div class="grid gap-2">
                  <Label for="rule-scope">{t('admin.flags.ruleScope')}</Label>
                  <Select
                    id="rule-scope"
                    bind:value={ruleForm.scopeType}
                    name="scopeType"
                    options={scopeOptions}
                    ariaLabel={t('admin.flags.ruleScope')}
                  />
                </div>
                {#if ruleForm.scopeType !== 'global'}
                  <div class="grid gap-2">
                    <Label for="rule-scope-id">{t('admin.flags.ruleScopeId')}</Label>
                    <Input
                      id="rule-scope-id"
                      bind:value={ruleForm.scopeId}
                      type="text"
                      name="scopeId"
                      class="font-mono"
                      autocomplete="off"
                      spellcheck="false"
                      placeholder={t('admin.flags.ruleScopeIdPlaceholder')}
                    />
                  </div>
                {/if}
                <div class="grid gap-2">
                  <Label for="rule-rollout">{t('admin.flags.ruleRollout')}</Label>
                  <Input
                    id="rule-rollout"
                    bind:value={ruleForm.rolloutPercentage}
                    type="number"
                    name="rolloutPercentage"
                    min="0"
                    max="100"
                    step="1"
                    inputmode="numeric"
                    placeholder={t('admin.flags.ruleRolloutPlaceholder')}
                  />
                </div>
                <div class="flex items-center gap-3 pt-1 sm:pt-6">
                  <Switch id="rule-enabled" bind:checked={ruleForm.enabled} />
                  <Label for="rule-enabled">{t('admin.flags.ruleEnabled')}</Label>
                </div>
              </div>
              <div class="flex justify-end">
                <Button type="submit" disabled={ruleForm.processing}>
                  <Plus class="size-4" aria-hidden="true" />
                  {ruleForm.processing ? t('admin.working') : t('admin.flags.ruleAdd')}
                </Button>
              </div>
            </form>
          {/if}
        {/if}
      </div>
      {#snippet footer()}
        <Button
          variant="outline"
          onclick={() => {
            rulesOpen = false;
          }}
        >
          {t('admin.close')}
        </Button>
      {/snippet}
    </Dialog>

    <!-- Experiment create / edit dialog -->
    <Dialog
      bind:open={experimentDialogOpen}
      title={experimentDialogMode === 'create'
        ? t('admin.flags.createExperiment')
        : t('admin.flags.editExperiment')}
      description={experimentDialogMode === 'create'
        ? t('admin.flags.createExperimentDescription')
        : t('admin.flags.editExperimentDescription')}
      class="w-[min(44rem,calc(100vw-2rem))]"
    >
      <form
        class="grid gap-3"
        novalidate
        onsubmit={(event) => {
          event.preventDefault();
          submitExperiment();
        }}
      >
        {#if experimentDialogMode === 'create'}
          <div class="grid gap-2">
            <Label for="experiment-key">{t('admin.flags.experimentKey')}</Label>
            <Input
              id="experiment-key"
              bind:value={experimentForm.experimentKey}
              type="text"
              name="experimentKey"
              class="font-mono"
              autocomplete="off"
              spellcheck="false"
              required
            />
            <p class="text-xs text-muted-foreground">{t('admin.flags.experimentKeyHint')}</p>
          </div>
        {:else}
          <div class="grid gap-1">
            <span class="text-sm font-medium">{t('admin.flags.experimentKey')}</span>
            <code class="break-all font-mono text-xs">{experimentForm.experimentKey}</code>
          </div>
        {/if}

        <div class="grid gap-2">
          <Label for="experiment-name">{t('admin.flags.name')}</Label>
          <Input
            id="experiment-name"
            bind:value={experimentForm.name}
            type="text"
            name="name"
            autocomplete="off"
            required
          />
        </div>

        <div class="grid gap-2">
          <Label for="experiment-description">{t('admin.flags.descriptionLabel')}</Label>
          <textarea
            id="experiment-description"
            bind:value={experimentForm.description}
            name="description"
            rows="2"
            placeholder={t('admin.flags.descriptionOptional')}
            class={TEXTAREA_CLASS}
          ></textarea>
        </div>

        <div class="grid gap-4 sm:grid-cols-2">
          <div class="grid gap-2">
            <Label for="experiment-status">{t('admin.flags.status')}</Label>
            <Select
              id="experiment-status"
              bind:value={experimentForm.status}
              name="status"
              options={statusOptions}
              ariaLabel={t('admin.flags.status')}
            />
          </div>
          <div class="grid gap-2">
            <Label for="experiment-traffic">{t('admin.flags.traffic')}</Label>
            <Input
              id="experiment-traffic"
              bind:value={experimentForm.trafficPercentage}
              type="number"
              name="trafficPercentage"
              min="0"
              max="100"
              step="1"
              inputmode="numeric"
              placeholder={t('admin.flags.rolloutHint')}
            />
          </div>
        </div>

        <div class="grid gap-2">
          <Label for="experiment-salt">{t('admin.flags.salt')}</Label>
          <Input
            id="experiment-salt"
            bind:value={experimentForm.salt}
            type="text"
            name="salt"
            class="font-mono"
            autocomplete="off"
            spellcheck="false"
            placeholder={t('admin.flags.saltOptional')}
          />
        </div>

        <div class="grid gap-3 rounded-lg border border-border p-4">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <h3 class="text-sm font-semibold">{t('admin.flags.variants')}</h3>
            <Button variant="outline" size="sm" onclick={addVariant}>
              <Plus class="size-4" aria-hidden="true" />
              {t('admin.flags.addVariant')}
            </Button>
          </div>
          {#each variantDrafts as variant, index (index)}
            <div
              class="grid gap-2 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_6rem_auto] sm:items-center"
            >
              <Input
                bind:value={variant.key}
                type="text"
                name={`variants.${index}.key`}
                class="font-mono"
                autocomplete="off"
                spellcheck="false"
                aria-label={`${t('admin.flags.variantKey')} ${index + 1}`}
                placeholder={t('admin.flags.variantKey')}
              />
              <Input
                bind:value={variant.label}
                type="text"
                name={`variants.${index}.label`}
                autocomplete="off"
                aria-label={`${t('admin.flags.variantLabel')} ${index + 1}`}
                placeholder={t('admin.flags.variantLabel')}
              />
              <Input
                bind:value={variant.weight}
                type="number"
                name={`variants.${index}.weight`}
                min="0"
                step="1"
                inputmode="numeric"
                aria-label={`${t('admin.flags.variantWeight')} ${index + 1}`}
                placeholder={t('admin.flags.variantWeight')}
              />
              <Button
                variant="outline"
                size="sm"
                disabled={variantDrafts.length <= 1}
                aria-label={`${t('admin.flags.removeVariant')} ${index + 1}`}
                onclick={() => removeVariant(index)}
              >
                <Trash2 class="size-4" aria-hidden="true" />
              </Button>
            </div>
          {/each}
        </div>

        {#if experimentError}
          <p class="text-sm font-medium text-destructive" role="alert">
            {experimentError}
          </p>
        {/if}
      </form>
      {#snippet footer()}
        <Button
          variant="outline"
          onclick={() => {
            experimentDialogOpen = false;
          }}
        >
          {t('common.cancel')}
        </Button>
        <Button disabled={experimentForm.processing} onclick={submitExperiment}>
          {experimentForm.processing
            ? t('admin.working')
            : experimentDialogMode === 'create'
              ? t('admin.actions.create')
              : t('admin.actions.save')}
        </Button>
      {/snippet}
    </Dialog>

    <!-- Experiment delete dialog -->
    <Dialog
      bind:open={experimentDeleteOpen}
      title={t('admin.flags.deleteExperiment')}
      description={t('admin.flags.deleteExperiment')}
    >
      <p class="text-sm text-muted-foreground">
        {t('admin.flags.deleteExperimentConfirm', {
          key: experimentDeleteTarget?.experimentKey ?? '',
        })}
      </p>
      {#if experimentDeleteError}
        <p class="text-sm font-medium text-destructive" role="alert">
          {experimentDeleteError}
        </p>
      {/if}
      {#snippet footer()}
        <Button
          variant="outline"
          onclick={() => {
            experimentDeleteOpen = false;
          }}
        >
          {t('common.cancel')}
        </Button>
        <Button
          variant="destructive"
          disabled={experimentDeleteForm.processing}
          onclick={confirmDeleteExperiment}
        >
          {t('admin.actions.delete')}
        </Button>
      {/snippet}
    </Dialog>

    <!-- Experiment results inspector dialog -->
    <Dialog
      bind:open={resultsOpen}
      title={t('admin.flags.resultsTitle')}
      description={t('admin.flags.resultsDescription', { key: resultsKey ?? '' })}
      class="w-[min(52rem,calc(100vw-2rem))]"
    >
      <div class="grid gap-4">
        {#if resultsLoading}
          <div class="flex items-center gap-2 text-sm text-muted-foreground" role="status">
            <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
            {t('admin.flags.resultsLoading')}
          </div>
        {:else if resultsFailed}
          <p class="text-sm font-medium text-destructive" role="alert">
            {t('admin.flags.resultsFailed')}
          </p>
        {:else if resultsData}
          <div class="flex flex-wrap items-center gap-2">
            <Badge variant={experimentStatusVariant(resultsData.status)}>
              {statusLabel(resultsData.status)}
            </Badge>
            <code class="font-mono text-xs text-muted-foreground">
              {resultsData.experimentKey}
            </code>
          </div>

          {#if !hasResultsData}
            <p class="text-sm text-muted-foreground">
              {t('admin.flags.resultsEmpty')}
            </p>
          {:else}
            <dl class="grid gap-4 sm:grid-cols-2">
              <div class="grid gap-1 rounded-lg border border-border p-3">
                <dt class="text-xs text-muted-foreground">
                  {t('admin.flags.resultsUniqueExposures')}
                </dt>
                <dd class="text-lg font-semibold tabular-nums">
                  {formatNumber(resultsData.totalUniqueExposures)}
                </dd>
              </div>
              <div class="grid gap-1 rounded-lg border border-border p-3">
                <dt class="text-xs text-muted-foreground">
                  {t('admin.flags.resultsTotalExposures')}
                </dt>
                <dd class="text-lg font-semibold tabular-nums">
                  {formatNumber(resultsData.totalExposures)}
                </dd>
              </div>
            </dl>

            {#each resultsData.variants as variant (variant.variantKey)}
              <div class="grid gap-3 rounded-lg border border-border p-4">
                <div class="flex flex-wrap items-center justify-between gap-2">
                  <div class="grid gap-0.5">
                    <h3 class="text-sm font-semibold">{variant.label}</h3>
                    <code class="font-mono text-xs text-muted-foreground">
                      {variant.variantKey}
                    </code>
                  </div>
                  <Badge variant="outline">
                    {t('admin.flags.variantWeight')}: {formatNumber(variant.weight)}
                  </Badge>
                </div>
                <dl class="flex flex-wrap gap-x-6 gap-y-2 text-sm">
                  <div class="flex items-center gap-2">
                    <dt class="text-muted-foreground">
                      {t('admin.flags.resultsUniqueExposures')}
                    </dt>
                    <dd class="font-medium tabular-nums">
                      {formatNumber(variant.uniqueExposures)}
                    </dd>
                  </div>
                  <div class="flex items-center gap-2">
                    <dt class="text-muted-foreground">
                      {t('admin.flags.resultsTotalExposures')}
                    </dt>
                    <dd class="font-medium tabular-nums">
                      {formatNumber(variant.totalExposures)}
                    </dd>
                  </div>
                </dl>

                {#if variant.outcomes.length === 0}
                  <p class="text-sm text-muted-foreground">
                    {t('admin.flags.resultsNoOutcomes')}
                  </p>
                {:else}
                  <Table caption={`${variant.label} ${t('admin.flags.resultsOutcomes')}`}>
                    <thead>
                      <tr>
                        <th scope="col">{t('admin.flags.resultsOutcomeKey')}</th>
                        <th scope="col">
                          <span class="block text-end">
                            {t('admin.flags.resultsTotalOutcomes')}
                          </span>
                        </th>
                        <th scope="col">
                          <span class="block text-end">{t('admin.flags.resultsConverted')}</span>
                        </th>
                        <th scope="col">
                          <span class="block text-end">
                            {t('admin.flags.resultsConversionRate')}
                          </span>
                        </th>
                        <th scope="col">
                          <span class="block text-end">{t('admin.flags.resultsSum')}</span>
                        </th>
                        <th scope="col">
                          <span class="block text-end">{t('admin.flags.resultsAverage')}</span>
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {#each variant.outcomes as outcome (outcome.outcomeKey)}
                        <tr>
                          <td>
                            <code class="font-mono text-xs">{outcome.outcomeKey}</code>
                          </td>
                          <td class="text-end tabular-nums">
                            {formatNumber(outcome.totalOutcomes)}
                          </td>
                          <td class="text-end tabular-nums">
                            {formatNumber(outcome.uniqueConvertedSubjects)}
                          </td>
                          <td class="text-end tabular-nums">
                            {formatPercent(outcome.conversionRate)}
                          </td>
                          <td class="text-end tabular-nums">{formatMetric(outcome.sumValue)}</td>
                          <td class="text-end tabular-nums">{formatMetric(outcome.avgValue)}</td>
                        </tr>
                      {/each}
                    </tbody>
                  </Table>
                {/if}
              </div>
            {/each}
          {/if}
        {/if}
      </div>
      {#snippet footer()}
        <Button
          variant="outline"
          onclick={() => {
            resultsOpen = false;
          }}
        >
          {t('admin.close')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</AppLayout>

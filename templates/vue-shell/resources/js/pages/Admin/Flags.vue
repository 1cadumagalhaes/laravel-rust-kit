<script setup lang="ts">
import { computed, ref } from 'vue';
import { Head, Link, router, useForm } from '@inertiajs/vue3';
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
} from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Dialog from '@/components/ui/Dialog.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Select from '@/components/ui/Select.vue';
import Switch from '@/components/ui/Switch.vue';
import Table from '@/components/ui/Table.vue';
import Tabs from '@/components/ui/Tabs.vue';
import type { SelectOption, TabItem } from '@/components/ui';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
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

type BadgeVariant = 'default' | 'secondary' | 'destructive' | 'outline' | 'success' | 'warning' | 'info';
type DialogMode = 'create' | 'edit';

interface VariantDraft {
  key: string;
  label: string;
  weight: string;
}

const TEXTAREA_CLASS =
  'flex min-h-20 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 md:text-sm';

const props = defineProps<AdminFlagsPageProps>();
const { t, formatDate, formatNumber } = useI18n();
const { hasPermission } = useShell();

const canManage = computed(() => hasPermission('admin.flags.manage'));
const activeTab = ref<string>('flags');
const notice = ref('');
const noticeVariant = ref<'success' | 'destructive'>('success');

const tabs = computed<TabItem[]>(() => [
  { value: 'flags', label: t('admin.flags.tabs.flags') },
  { value: 'experiments', label: t('admin.flags.tabs.experiments') },
]);

const scopeOptions = computed<SelectOption[]>(() => [
  { value: 'global', label: t('admin.scope.global') },
  { value: 'account', label: t('admin.scope.account') },
  { value: 'user', label: t('admin.scope.user') },
]);

const statusOptions = computed<SelectOption[]>(() => [
  { value: 'draft', label: t('admin.status.draft') },
  { value: 'running', label: t('admin.status.running') },
  { value: 'paused', label: t('admin.status.paused') },
  { value: 'completed', label: t('admin.status.completed') },
]);

// ---------------------------------------------------------------------------
// Flags
// ---------------------------------------------------------------------------

const flagDialogOpen = ref(false);
const flagDialogMode = ref<DialogMode>('create');
const editingFlagKey = ref<string | null>(null);
const flagError = ref('');
const flagForm = useForm({
  flagKey: '',
  name: '',
  description: '',
  enabled: false,
  rolloutPercentage: '0',
  salt: '',
});

const flagDeleteOpen = ref(false);
const flagDeleteTarget = ref<FeatureFlagDto | null>(null);
const flagDeleteError = ref('');
const flagDeleteForm = useForm({});

function showNotice(message: string, variant: 'success' | 'destructive' = 'success'): void {
  notice.value = message;
  noticeVariant.value = variant;
}

function openCreateFlag(): void {
  flagDialogMode.value = 'create';
  editingFlagKey.value = null;
  flagError.value = '';
  flagForm.clearErrors();
  flagForm.flagKey = '';
  flagForm.name = '';
  flagForm.description = '';
  flagForm.enabled = false;
  flagForm.rolloutPercentage = '0';
  flagForm.salt = '';
  flagDialogOpen.value = true;
}

function openEditFlag(flag: FeatureFlagDto): void {
  flagDialogMode.value = 'edit';
  editingFlagKey.value = flag.flagKey;
  flagError.value = '';
  flagForm.clearErrors();
  flagForm.flagKey = flag.flagKey;
  flagForm.name = flag.name;
  flagForm.description = flag.description ?? '';
  flagForm.enabled = flag.enabled;
  flagForm.rolloutPercentage = String(flag.rolloutPercentage);
  flagForm.salt = flag.salt;
  flagDialogOpen.value = true;
}

function submitFlag(): void {
  flagError.value = '';
  const key = flagForm.flagKey.trim();
  if (flagDialogMode.value === 'create' && key === '') {
    flagError.value = t('admin.flags.flagInvalid');
    return;
  }
  const name = flagForm.name.trim();
  const rollout = Number(flagForm.rolloutPercentage);
  if (name === '' || !Number.isInteger(rollout) || rollout < 0 || rollout > 100) {
    flagError.value = t('admin.flags.flagInvalid');
    return;
  }
  const description = flagForm.description.trim();
  const salt = flagForm.salt.trim();

  if (flagDialogMode.value === 'create') {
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
          flagDialogOpen.value = false;
          showNotice(t('admin.flags.flagSaved'));
        },
        onError: () => {
          flagError.value = t('admin.error');
        },
      });
    return;
  }

  const editingKey = editingFlagKey.value;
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
        flagDialogOpen.value = false;
        showNotice(t('admin.flags.flagSaved'));
      },
      onError: () => {
        flagError.value = t('admin.error');
      },
    });
}

function askDeleteFlag(flag: FeatureFlagDto): void {
  flagDeleteError.value = '';
  flagDeleteTarget.value = flag;
  flagDeleteOpen.value = true;
}

function confirmDeleteFlag(): void {
  const target = flagDeleteTarget.value;
  if (!target) {
    return;
  }
  flagDeleteError.value = '';
  flagDeleteForm.delete(`/admin/flags/${encodeURIComponent(target.flagKey)}`, {
    preserveScroll: true,
    onSuccess: () => {
      flagDeleteOpen.value = false;
      if (rulesKey.value === target.flagKey) {
        rulesOpen.value = false;
        rulesKey.value = null;
      }
      showNotice(t('admin.flags.flagDeleted'));
    },
    onError: () => {
      flagDeleteError.value = t('admin.error');
    },
  });
}

// ---------------------------------------------------------------------------
// Flag rules
// ---------------------------------------------------------------------------

const rulesOpen = ref(false);
const rulesKey = ref<string | null>(null);
const ruleError = ref('');
const ruleSuccess = ref('');
const removingRuleId = ref<string | null>(null);

const ruleForm = useForm({
  scopeType: 'global',
  scopeId: '',
  enabled: true,
  rolloutPercentage: '',
});
const ruleDeleteForm = useForm({});

const activeRulesFlag = computed<FeatureFlagDto | null>(
  () => props.flags.find((flag) => flag.flagKey === rulesKey.value) ?? null,
);

function openRules(flag: FeatureFlagDto): void {
  rulesKey.value = flag.flagKey;
  ruleError.value = '';
  ruleSuccess.value = '';
  removingRuleId.value = null;
  ruleForm.clearErrors();
  ruleForm.scopeType = 'global';
  ruleForm.scopeId = '';
  ruleForm.enabled = true;
  ruleForm.rolloutPercentage = '';
  rulesOpen.value = true;
}

function submitRule(): void {
  const flagKey = rulesKey.value;
  if (flagKey === null) {
    return;
  }
  ruleError.value = '';
  ruleSuccess.value = '';
  const scopeType = ruleForm.scopeType as FlagScopeType;
  const scopeId = scopeType === 'global' ? null : ruleForm.scopeId.trim();
  if (scopeType !== 'global' && (scopeId === null || scopeId === '')) {
    ruleError.value = t('admin.flags.ruleScopeIdRequired');
    return;
  }
  const rawRollout = ruleForm.rolloutPercentage.trim();
  let rolloutPercentage: number | null = null;
  if (rawRollout !== '') {
    const parsed = Number(rawRollout);
    if (!Number.isInteger(parsed) || parsed < 0 || parsed > 100) {
      ruleError.value = t('admin.flags.ruleRolloutInvalid');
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
        removingRuleId.value = null;
        ruleSuccess.value = t('admin.flags.ruleAdded');
      },
      onError: () => {
        ruleError.value = t('admin.error');
      },
    });
}

function askRemoveRule(ruleId: string): void {
  ruleError.value = '';
  ruleSuccess.value = '';
  removingRuleId.value = ruleId;
}

function cancelRemoveRule(): void {
  removingRuleId.value = null;
}

function confirmRemoveRule(flagKey: string, ruleId: string): void {
  ruleError.value = '';
  ruleSuccess.value = '';
  ruleDeleteForm.delete(
    `/admin/flags/${encodeURIComponent(flagKey)}/rules/${encodeURIComponent(ruleId)}`,
    {
      preserveScroll: true,
      preserveState: true,
      onSuccess: () => {
        removingRuleId.value = null;
        ruleSuccess.value = t('admin.flags.ruleRemoved');
      },
      onError: () => {
        ruleError.value = t('admin.error');
      },
    },
  );
}

// ---------------------------------------------------------------------------
// Experiments
// ---------------------------------------------------------------------------

const experimentDialogOpen = ref(false);
const experimentDialogMode = ref<DialogMode>('create');
const editingExperimentKey = ref<string | null>(null);
const experimentError = ref('');
const variantDrafts = ref<VariantDraft[]>([]);
const experimentForm = useForm({
  experimentKey: '',
  name: '',
  description: '',
  status: 'draft',
  trafficPercentage: '100',
  salt: '',
});

const experimentDeleteOpen = ref(false);
const experimentDeleteTarget = ref<ExperimentDto | null>(null);
const experimentDeleteError = ref('');
const experimentDeleteForm = useForm({});

function openCreateExperiment(): void {
  experimentDialogMode.value = 'create';
  editingExperimentKey.value = null;
  experimentError.value = '';
  experimentForm.clearErrors();
  experimentForm.experimentKey = '';
  experimentForm.name = '';
  experimentForm.description = '';
  experimentForm.status = 'draft';
  experimentForm.trafficPercentage = '100';
  experimentForm.salt = '';
  variantDrafts.value = [
    { key: 'control', label: t('admin.flags.defaultVariantControl'), weight: '1' },
    { key: 'treatment', label: t('admin.flags.defaultVariantTreatment'), weight: '1' },
  ];
  experimentDialogOpen.value = true;
}

function openEditExperiment(experiment: ExperimentDto): void {
  experimentDialogMode.value = 'edit';
  editingExperimentKey.value = experiment.experimentKey;
  experimentError.value = '';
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
  variantDrafts.value = drafts.length > 0 ? drafts : [{ key: '', label: '', weight: '1' }];
  experimentDialogOpen.value = true;
}

function addVariant(): void {
  variantDrafts.value = [...variantDrafts.value, { key: '', label: '', weight: '1' }];
}

function removeVariant(index: number): void {
  if (variantDrafts.value.length <= 1) {
    return;
  }
  variantDrafts.value = variantDrafts.value.filter((_, position) => position !== index);
}

function submitExperiment(): void {
  experimentError.value = '';
  const variants: ExperimentVariant[] = [];
  for (const draft of variantDrafts.value) {
    const key = draft.key.trim();
    const label = draft.label.trim();
    const weight = Number(draft.weight);
    if (key === '' || label === '' || !Number.isInteger(weight) || weight < 0) {
      experimentError.value = t('admin.flags.variantInvalid');
      return;
    }
    variants.push({ key, label, weight });
  }
  if (variants.length === 0) {
    experimentError.value = t('admin.flags.experimentInvalid');
    return;
  }
  const experimentKey = experimentForm.experimentKey.trim();
  const name = experimentForm.name.trim();
  const traffic = Number(experimentForm.trafficPercentage);
  if (
    name === '' ||
    (experimentDialogMode.value === 'create' && experimentKey === '') ||
    !Number.isInteger(traffic) ||
    traffic < 0 ||
    traffic > 100
  ) {
    experimentError.value = t('admin.flags.experimentInvalid');
    return;
  }
  const description = experimentForm.description.trim();
  const salt = experimentForm.salt.trim();
  const status = experimentForm.status as ExperimentStatus;

  if (experimentDialogMode.value === 'create') {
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
          experimentDialogOpen.value = false;
          showNotice(t('admin.flags.experimentSaved'));
        },
        onError: () => {
          experimentError.value = t('admin.error');
        },
      });
    return;
  }

  const editingKey = editingExperimentKey.value;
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
        experimentDialogOpen.value = false;
        showNotice(t('admin.flags.experimentSaved'));
      },
      onError: () => {
        experimentError.value = t('admin.error');
      },
    });
}

function askDeleteExperiment(experiment: ExperimentDto): void {
  experimentDeleteError.value = '';
  experimentDeleteTarget.value = experiment;
  experimentDeleteOpen.value = true;
}

function confirmDeleteExperiment(): void {
  const target = experimentDeleteTarget.value;
  if (!target) {
    return;
  }
  experimentDeleteError.value = '';
  experimentDeleteForm.delete(`/admin/experiments/${encodeURIComponent(target.experimentKey)}`, {
    preserveScroll: true,
    onSuccess: () => {
      experimentDeleteOpen.value = false;
      showNotice(t('admin.flags.experimentDeleted'));
    },
    onError: () => {
      experimentDeleteError.value = t('admin.error');
    },
  });
}

// ---------------------------------------------------------------------------
// Experiment results inspector
// ---------------------------------------------------------------------------

const resultsOpen = ref(false);
const resultsKey = ref<string | null>(null);
const resultsData = ref<ExperimentResultsDto | null>(null);
const resultsLoading = ref(false);
const resultsFailed = ref(false);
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
  resultsKey.value = experimentKey;
  resultsOpen.value = true;
  resultsData.value = null;
  resultsFailed.value = false;
  resultsLoading.value = true;
  try {
    const response = await fetch(
      `/admin/experiments/${encodeURIComponent(experimentKey)}/results`,
      {
        headers: { Accept: 'application/json' },
        credentials: 'same-origin',
      },
    );
    if (!response.ok) {
      throw new Error(`HTTP ${response.status}`);
    }
    const payload: unknown = await response.json();
    if (!isExperimentResults(payload)) {
      throw new Error('invalid payload');
    }
    if (requestId === resultsRequestId) {
      resultsData.value = payload;
    }
  } catch {
    if (requestId === resultsRequestId) {
      resultsFailed.value = true;
    }
  } finally {
    if (requestId === resultsRequestId) {
      resultsLoading.value = false;
    }
  }
}

const hasResultsData = computed<boolean>(() => {
  const data = resultsData.value;
  if (!data) {
    return false;
  }
  return (
    data.totalExposures > 0 ||
    data.variants.some((variant) => variant.outcomes.length > 0)
  );
});

// ---------------------------------------------------------------------------
// Labels and formatting
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Inline toggle
// ---------------------------------------------------------------------------

const togglingFlagKey = ref<string | null>(null);

function toggleFlag(flag: FeatureFlagDto, nextEnabled: boolean): void {
  if (!canManage.value || togglingFlagKey.value !== null) {
    return;
  }
  togglingFlagKey.value = flag.flagKey;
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
      togglingFlagKey.value = null;
    },
  });
}

// ---------------------------------------------------------------------------
// Live simulator
// ---------------------------------------------------------------------------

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

const simulatorOptions = computed<SelectOption[]>(() => {
  const keys = [...props.flags.map((flag) => flag.flagKey), ...SIMULATOR_FALLBACK_KEYS];
  return [...new Set(keys)].map((key) => ({ value: key, label: key }));
});

const selectedSimulatorKey = ref<string>('');
const simulatorLoading = ref(false);
const simulatorError = ref('');
const simulatorResult = ref<SimulatorResult | null>(null);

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
  const flagKey = selectedSimulatorKey.value;
  if (flagKey === '' || simulatorLoading.value) {
    return;
  }
  simulatorLoading.value = true;
  simulatorError.value = '';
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
      simulatorResult.value = null;
      simulatorError.value = t('admin.flags.simulator.evaluateError');
      return;
    }
    simulatorResult.value = parsed;
  } catch {
    simulatorResult.value = null;
    simulatorError.value = t('admin.flags.simulator.evaluateError');
  } finally {
    simulatorLoading.value = false;
  }
}
</script>

<template>
  <AppLayout>
    <Head :title="t('admin.flags.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">{{ t('admin.flags.title') }}</h1>
          <p class="text-sm text-muted-foreground">{{ t('admin.flags.description') }}</p>
        </div>
        <div v-if="canManage" class="flex flex-wrap items-center gap-2">
          <Button @click="openCreateFlag">
            <Plus class="size-4" aria-hidden="true" />
            {{ t('admin.flags.createFlag') }}
          </Button>
          <Button variant="outline" @click="openCreateExperiment">
            <Plus class="size-4" aria-hidden="true" />
            {{ t('admin.flags.createExperiment') }}
          </Button>
        </div>
      </header>

      <p v-if="!canManage" class="text-sm text-muted-foreground">
        {{ t('admin.flags.manageDenied') }}
      </p>

      <Alert
        v-if="notice"
        :variant="noticeVariant"
        :role="noticeVariant === 'destructive' ? 'alert' : 'status'"
      >
        <CircleAlert
          v-if="noticeVariant === 'destructive'"
          class="mt-0.5 size-5 shrink-0 text-destructive"
          aria-hidden="true"
        />
        <CircleCheck v-else class="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
        <AlertDescription class="flex-1 text-foreground/90">{{ notice }}</AlertDescription>
        <Button variant="ghost" size="sm" :aria-label="t('admin.close')" @click="notice = ''">
          <X class="size-4" aria-hidden="true" />
        </Button>
      </Alert>

      <!-- Live demo and simulator -->
      <Card>
        <CardHeader>
          <CardTitle as="h2" class="flex items-center gap-2">
            <FlaskConical class="size-4 text-muted-foreground" aria-hidden="true" />
            {{ t('admin.flags.simulator.title') }}
          </CardTitle>
          <CardDescription>{{ t('admin.flags.simulator.description') }}</CardDescription>
        </CardHeader>

        <CardContent class="grid gap-4">
          <section class="grid gap-2" aria-labelledby="flag-live-screens-heading">
            <h3
              id="flag-live-screens-heading"
              class="text-xs font-semibold uppercase tracking-wide text-muted-foreground"
            >
              {{ t('admin.flags.simulator.liveScreensHeading') }}
            </h3>
            <ul class="grid gap-2 md:grid-cols-3">
              <li
                v-for="screen in simulatorScreens"
                :key="`${screen.flagKey}:${screen.href}`"
                class="grid gap-1 rounded-lg border border-border p-3"
              >
                <code class="whitespace-nowrap font-mono text-xs text-foreground">
                  {{ screen.flagKey }}
                </code>
                <p class="text-sm text-muted-foreground">{{ t(screen.labelKey) }}</p>
                <Link
                  :href="screen.href"
                  class="inline-flex min-h-10 items-center gap-1 rounded-sm text-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
                >
                  <ExternalLink class="size-3.5 shrink-0" aria-hidden="true" />
                  {{ t('admin.flags.simulator.openScreen') }}
                  <span class="sr-only">{{ t(screen.labelKey) }}</span>
                </Link>
              </li>
            </ul>
          </section>

          <section class="grid gap-3 rounded-lg border border-border p-4">
            <div class="grid gap-2 sm:max-w-sm">
              <Label for="flag-simulator-key">{{ t('admin.flags.simulator.flagLabel') }}</Label>
              <Select
                id="flag-simulator-key"
                v-model="selectedSimulatorKey"
                :options="simulatorOptions"
                :placeholder="t('admin.flags.simulator.flagPlaceholder')"
                :disabled="simulatorLoading"
              />
            </div>

            <div class="flex flex-wrap items-center gap-2">
              <Button
                :disabled="simulatorLoading || selectedSimulatorKey === ''"
                @click="evaluateSimulatorFlag"
              >
                <LoaderCircle
                  v-if="simulatorLoading"
                  class="size-4 shrink-0 animate-spin"
                  aria-hidden="true"
                />
                {{
                  simulatorLoading
                    ? t('admin.flags.simulator.evaluating')
                    : t('admin.flags.simulator.evaluateAction')
                }}
              </Button>
              <p v-if="props.flags.length === 0" class="text-sm text-muted-foreground">
                {{ t('admin.flags.simulator.noFlags') }}
              </p>
            </div>

            <div role="status" aria-live="polite" class="grid gap-2 text-sm">
              <p v-if="simulatorError" class="font-medium text-destructive">{{ simulatorError }}</p>
              <p v-else-if="!simulatorResult" class="text-muted-foreground">
                {{ t('admin.flags.simulator.resultNone') }}
              </p>
              <template v-else>
                <div class="flex flex-wrap items-center gap-2">
                  <Badge
                    :variant="
                      simulatorResult.enabled === null
                        ? 'outline'
                        : simulatorResult.enabled
                          ? 'success'
                          : 'outline'
                    "
                  >
                    {{
                      simulatorResult.enabled === null
                        ? t('admin.dash')
                        : simulatorResult.enabled
                          ? t('admin.flags.simulator.resultEnabled')
                          : t('admin.flags.simulator.resultDisabled')
                    }}
                  </Badge>
                </div>
                <dl class="grid gap-1 sm:grid-cols-2">
                  <div class="flex items-baseline justify-between gap-2">
                    <dt class="text-muted-foreground">
                      {{ t('admin.flags.simulator.resultReason') }}
                    </dt>
                    <dd class="font-medium tabular-nums">
                      {{ simulatorResult.reason ?? t('admin.dash') }}
                    </dd>
                  </div>
                  <div class="flex items-baseline justify-between gap-2">
                    <dt class="text-muted-foreground">
                      {{ t('admin.flags.simulator.resultBucket') }}
                    </dt>
                    <dd class="font-medium tabular-nums">
                      {{ simulatorResult.bucket ?? t('admin.dash') }}
                    </dd>
                  </div>
                  <div class="flex items-baseline justify-between gap-2">
                    <dt class="text-muted-foreground">
                      {{ t('admin.flags.simulator.resultRollout') }}
                    </dt>
                    <dd class="font-medium tabular-nums">
                      {{
                        simulatorResult.rolloutPercentage === null
                          ? t('admin.dash')
                          : `${formatNumber(simulatorResult.rolloutPercentage)}%`
                      }}
                    </dd>
                  </div>
                  <div class="flex items-baseline justify-between gap-2">
                    <dt class="text-muted-foreground">
                      {{ t('admin.flags.simulator.resultScope') }}
                    </dt>
                    <dd class="font-medium tabular-nums">
                      {{ simulatorResult.matchedRuleScope ?? t('admin.dash') }}
                    </dd>
                  </div>
                </dl>
              </template>
            </div>
          </section>
        </CardContent>
      </Card>

      <Tabs v-model="activeTab" :tabs="tabs">
        <template #tab-flags>
          <Card>
            <CardHeader>
              <CardTitle as="h2" class="flex items-center gap-2">
                <Flag class="size-4 text-muted-foreground" aria-hidden="true" />
                {{ t('admin.flags.captionFlags') }}
              </CardTitle>
              <CardDescription class="tabular-nums">
                {{ t('admin.pagination.total', { total: formatNumber(props.flags.length) }) }}
              </CardDescription>
            </CardHeader>

            <CardContent>
              <div
                v-if="props.flags.length === 0"
                class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
              >
                <Flag class="size-6 text-muted-foreground" aria-hidden="true" />
                <p class="text-sm font-medium">{{ t('admin.flags.emptyFlags') }}</p>
                <p class="text-sm text-muted-foreground">{{ t('admin.flags.emptyFlagsHint') }}</p>
              </div>

              <Table v-else :caption="t('admin.flags.captionFlags')">
                <thead>
                  <tr>
                    <th scope="col" class="whitespace-nowrap">{{ t('admin.flags.key') }}</th>
                    <th scope="col">{{ t('admin.flags.name') }}</th>
                    <th scope="col" class="whitespace-nowrap">{{ t('admin.flags.enabled') }}</th>
                    <th scope="col">
                      <span class="block whitespace-nowrap text-end">{{ t('admin.flags.rollout') }}</span>
                    </th>
                    <th scope="col">
                      <span class="block text-end">{{ t('admin.flags.rulesCount') }}</span>
                    </th>
                    <th scope="col">{{ t('admin.flags.updatedAt') }}</th>
                    <th scope="col"><span class="sr-only">{{ t('common.actions') }}</span></th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="flag in props.flags" :key="flag.id">
                    <td class="whitespace-nowrap">
                      <code class="whitespace-nowrap font-mono text-xs">{{ flag.flagKey }}</code>
                    </td>
                    <td>
                      <div class="grid gap-0.5">
                        <span class="font-medium">{{ flag.name }}</span>
                        <span
                          v-if="flag.description"
                          class="line-clamp-1 max-w-xs text-xs text-muted-foreground"
                        >
                          {{ flag.description }}
                        </span>
                      </div>
                    </td>
                    <td class="whitespace-nowrap">
                      <div class="flex flex-nowrap items-center gap-2">
                        <Switch
                          :model-value="flag.enabled"
                          :disabled="!canManage || togglingFlagKey === flag.flagKey"
                          :aria-label="t('admin.flags.toggleAria', { key: flag.flagKey })"
                          @update:model-value="
                            (value: boolean) => toggleFlag(flag, Boolean(value))
                          "
                        />
                        <Badge :variant="flag.enabled ? 'success' : 'outline'">
                          {{ flag.enabled ? t('admin.flags.enabled') : t('admin.flags.disabled') }}
                        </Badge>
                      </div>
                    </td>
                    <td class="text-end tabular-nums">
                      {{ formatNumber(flag.rolloutPercentage) }}%
                    </td>
                    <td class="text-end tabular-nums">{{ formatNumber(flag.rules.length) }}</td>
                    <td class="whitespace-nowrap tabular-nums">
                      {{ formatDate(flag.updatedAt) || t('admin.dash') }}
                    </td>
                    <td>
                      <div class="flex flex-nowrap items-center justify-end gap-1.5 whitespace-nowrap">
                        <Button variant="outline" size="sm" @click="openRules(flag)">
                          {{ t('admin.actions.rules') }}
                          <span class="sr-only">{{ flag.flagKey }}</span>
                        </Button>
                        <template v-if="canManage">
                          <Button variant="ghost" size="sm" @click="openEditFlag(flag)">
                            <Pencil class="size-4" aria-hidden="true" />
                            {{ t('admin.actions.edit') }}
                            <span class="sr-only">{{ flag.flagKey }}</span>
                          </Button>
                          <Button variant="ghost" size="sm" @click="askDeleteFlag(flag)">
                            <Trash2 class="size-4" aria-hidden="true" />
                            {{ t('admin.actions.delete') }}
                            <span class="sr-only">{{ flag.flagKey }}</span>
                          </Button>
                        </template>
                      </div>
                    </td>
                  </tr>
                </tbody>
              </Table>
            </CardContent>
          </Card>
        </template>

        <template #tab-experiments>
          <Card>
            <CardHeader>
              <CardTitle as="h2" class="flex items-center gap-2">
                <FlaskConical class="size-4 text-muted-foreground" aria-hidden="true" />
                {{ t('admin.flags.captionExperiments') }}
              </CardTitle>
              <CardDescription class="tabular-nums">
                {{ t('admin.pagination.total', { total: formatNumber(props.experiments.length) }) }}
              </CardDescription>
            </CardHeader>

            <CardContent>
              <div
                v-if="props.experiments.length === 0"
                class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center"
              >
                <FlaskConical class="size-6 text-muted-foreground" aria-hidden="true" />
                <p class="text-sm font-medium">{{ t('admin.flags.emptyExperiments') }}</p>
                <p class="text-sm text-muted-foreground">
                  {{ t('admin.flags.emptyExperimentsHint') }}
                </p>
              </div>

              <Table v-else :caption="t('admin.flags.captionExperiments')">
                <thead>
                  <tr>
                    <th scope="col" class="whitespace-nowrap">{{ t('admin.flags.key') }}</th>
                    <th scope="col">{{ t('admin.flags.name') }}</th>
                    <th scope="col" class="whitespace-nowrap">{{ t('admin.flags.status') }}</th>
                    <th scope="col">
                      <span class="block text-end">{{ t('admin.flags.traffic') }}</span>
                    </th>
                    <th scope="col">{{ t('admin.flags.variants') }}</th>
                    <th scope="col">{{ t('admin.flags.updatedAt') }}</th>
                    <th scope="col"><span class="sr-only">{{ t('common.actions') }}</span></th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="experiment in props.experiments" :key="experiment.id">
                    <td class="whitespace-nowrap">
                      <code class="whitespace-nowrap font-mono text-xs">
                        {{ experiment.experimentKey }}
                      </code>
                    </td>
                    <td>
                      <div class="grid gap-0.5">
                        <span class="font-medium">{{ experiment.name }}</span>
                        <span
                          v-if="experiment.description"
                          class="line-clamp-1 max-w-xs text-xs text-muted-foreground"
                        >
                          {{ experiment.description }}
                        </span>
                      </div>
                    </td>
                    <td>
                      <Badge :variant="experimentStatusVariant(experiment.status)">
                        {{ statusLabel(experiment.status) }}
                      </Badge>
                    </td>
                    <td class="text-end tabular-nums">
                      {{ formatNumber(experiment.trafficPercentage) }}%
                    </td>
                    <td>
                      <span class="text-xs text-muted-foreground">
                        {{ variantsLabel(experiment.variants) }}
                      </span>
                    </td>
                    <td class="whitespace-nowrap tabular-nums">
                      {{ formatDate(experiment.updatedAt) || t('admin.dash') }}
                    </td>
                    <td>
                      <div class="flex flex-nowrap items-center justify-end gap-1.5 whitespace-nowrap">
                        <Button
                          variant="outline"
                          size="sm"
                          @click="openResults(experiment.experimentKey)"
                        >
                          <Eye class="size-4" aria-hidden="true" />
                          {{ t('admin.actions.results') }}
                          <span class="sr-only">{{ experiment.experimentKey }}</span>
                        </Button>
                        <template v-if="canManage">
                          <Button variant="ghost" size="sm" @click="openEditExperiment(experiment)">
                            <Pencil class="size-4" aria-hidden="true" />
                            {{ t('admin.actions.edit') }}
                            <span class="sr-only">{{ experiment.experimentKey }}</span>
                          </Button>
                          <Button
                            variant="ghost"
                            size="sm"
                            @click="askDeleteExperiment(experiment)"
                          >
                            <Trash2 class="size-4" aria-hidden="true" />
                            {{ t('admin.actions.delete') }}
                            <span class="sr-only">{{ experiment.experimentKey }}</span>
                          </Button>
                        </template>
                      </div>
                    </td>
                  </tr>
                </tbody>
              </Table>
            </CardContent>
          </Card>
        </template>
      </Tabs>

      <!-- Flag create / edit dialog -->
      <Dialog
        v-model:open="flagDialogOpen"
        :title="
          flagDialogMode === 'create' ? t('admin.flags.createFlag') : t('admin.flags.editFlag')
        "
        :description="
          flagDialogMode === 'create'
            ? t('admin.flags.createFlagDescription')
            : t('admin.flags.editFlagDescription')
        "
      >
        <form class="grid gap-3" novalidate @submit.prevent="submitFlag">
          <div v-if="flagDialogMode === 'create'" class="grid gap-2">
            <Label for="flag-key">{{ t('admin.flags.key') }}</Label>
            <Input
              id="flag-key"
              v-model="flagForm.flagKey"
              type="text"
              name="flagKey"
              class="font-mono"
              autocomplete="off"
              spellcheck="false"
              required
            />
            <p class="text-xs text-muted-foreground">{{ t('admin.flags.flagKeyHint') }}</p>
          </div>
          <div v-else class="grid gap-1">
            <span class="text-sm font-medium">{{ t('admin.flags.key') }}</span>
            <code class="break-all font-mono text-xs">{{ flagForm.flagKey }}</code>
          </div>

          <div class="grid gap-2">
            <Label for="flag-name">{{ t('admin.flags.name') }}</Label>
            <Input
              id="flag-name"
              v-model="flagForm.name"
              type="text"
              name="name"
              autocomplete="off"
              required
            />
          </div>

          <div class="grid gap-2">
            <Label for="flag-description">{{ t('admin.flags.descriptionLabel') }}</Label>
            <textarea
              id="flag-description"
              v-model="flagForm.description"
              name="description"
              rows="2"
              :placeholder="t('admin.flags.descriptionOptional')"
              :class="TEXTAREA_CLASS"
            />
          </div>

          <div class="flex items-center gap-3">
            <Switch id="flag-enabled" v-model="flagForm.enabled" />
            <Label for="flag-enabled">{{ t('admin.flags.enabled') }}</Label>
          </div>

          <div class="grid gap-2">
            <Label for="flag-rollout">{{ t('admin.flags.rollout') }}</Label>
            <Input
              id="flag-rollout"
              v-model="flagForm.rolloutPercentage"
              type="number"
              name="rolloutPercentage"
              min="0"
              max="100"
              step="1"
              inputmode="numeric"
              :placeholder="t('admin.flags.rolloutHint')"
            />
          </div>

          <div class="grid gap-2">
            <Label for="flag-salt">{{ t('admin.flags.salt') }}</Label>
            <Input
              id="flag-salt"
              v-model="flagForm.salt"
              type="text"
              name="salt"
              class="font-mono"
              autocomplete="off"
              spellcheck="false"
              :placeholder="t('admin.flags.saltOptional')"
            />
          </div>

          <p v-if="flagError" class="text-sm font-medium text-destructive" role="alert">
            {{ flagError }}
          </p>
        </form>
        <template #footer>
          <Button variant="outline" @click="flagDialogOpen = false">
            {{ t('common.cancel') }}
          </Button>
          <Button :disabled="flagForm.processing" @click="submitFlag">
            {{
              flagForm.processing
                ? t('admin.working')
                : flagDialogMode === 'create'
                  ? t('admin.actions.create')
                  : t('admin.actions.save')
            }}
          </Button>
        </template>
      </Dialog>

      <!-- Flag delete dialog -->
      <Dialog
        v-model:open="flagDeleteOpen"
        :title="t('admin.flags.deleteFlag')"
        :description="t('admin.flags.deleteFlag')"
      >
        <p class="text-sm text-muted-foreground">
          {{
            t('admin.flags.deleteFlagConfirm', {
              key: flagDeleteTarget?.flagKey ?? '',
              count: flagDeleteTarget?.rules.length ?? 0,
            })
          }}
        </p>
        <p v-if="flagDeleteError" class="text-sm font-medium text-destructive" role="alert">
          {{ flagDeleteError }}
        </p>
        <template #footer>
          <Button variant="outline" @click="flagDeleteOpen = false">
            {{ t('common.cancel') }}
          </Button>
          <Button
            variant="destructive"
            :disabled="flagDeleteForm.processing"
            @click="confirmDeleteFlag"
          >
            {{ t('admin.actions.delete') }}
          </Button>
        </template>
      </Dialog>

      <!-- Flag rules dialog -->
      <Dialog
        v-model:open="rulesOpen"
        :title="t('admin.flags.rulesTitle')"
        :description="
          activeRulesFlag
            ? t('admin.flags.rulesDescription', { key: activeRulesFlag.flagKey })
            : ''
        "
        class="w-[min(48rem,calc(100vw-2rem))]"
      >
        <div class="grid gap-4">
          <p v-if="ruleSuccess" class="text-sm font-medium text-success" role="status">
            {{ ruleSuccess }}
          </p>
          <p v-if="ruleError" class="text-sm font-medium text-destructive" role="alert">
            {{ ruleError }}
          </p>

          <template v-if="activeRulesFlag">
            <p v-if="activeRulesFlag.rules.length === 0" class="text-sm text-muted-foreground">
              {{ t('admin.flags.rulesEmpty') }}
            </p>

            <Table v-else :caption="t('admin.flags.rulesCaption')">
              <thead>
                <tr>
                  <th scope="col">{{ t('admin.flags.ruleScope') }}</th>
                  <th scope="col">{{ t('admin.flags.ruleScopeId') }}</th>
                  <th scope="col">{{ t('admin.flags.enabled') }}</th>
                  <th scope="col">
                    <span class="block text-end">{{ t('admin.flags.ruleRollout') }}</span>
                  </th>
                  <th v-if="canManage" scope="col">
                    <span class="sr-only">{{ t('common.actions') }}</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="rule in activeRulesFlag.rules" :key="rule.id">
                  <td>
                    <Badge variant="outline">{{ scopeLabel(rule.scopeType) }}</Badge>
                  </td>
                  <td>
                    <code v-if="rule.scopeId" class="break-all font-mono text-xs">
                      {{ rule.scopeId }}
                    </code>
                    <span v-else class="text-muted-foreground">{{ t('admin.dash') }}</span>
                  </td>
                  <td>
                    <Badge :variant="rule.enabled ? 'success' : 'outline'">
                      {{ rule.enabled ? t('admin.flags.enabled') : t('admin.flags.disabled') }}
                    </Badge>
                  </td>
                  <td class="text-end tabular-nums">
                    {{
                      rule.rolloutPercentage === null
                        ? t('admin.dash')
                        : `${formatNumber(rule.rolloutPercentage)}%`
                    }}
                  </td>
                  <td v-if="canManage" class="text-end">
                    <div
                      v-if="removingRuleId === rule.id"
                      class="flex flex-col items-end gap-1"
                    >
                      <p class="text-xs text-muted-foreground">
                        {{ t('admin.flags.ruleRemoveConfirm', { scope: scopeLabel(rule.scopeType) }) }}
                      </p>
                      <div class="flex flex-wrap justify-end gap-1">
                        <Button variant="outline" size="sm" @click="cancelRemoveRule">
                          {{ t('common.cancel') }}
                        </Button>
                        <Button
                          variant="destructive"
                          size="sm"
                          :disabled="ruleDeleteForm.processing"
                          @click="confirmRemoveRule(activeRulesFlag.flagKey, rule.id)"
                        >
                          {{ t('common.remove') }}
                        </Button>
                      </div>
                    </div>
                    <Button
                      v-else
                      variant="ghost"
                      size="sm"
                      @click="askRemoveRule(rule.id)"
                    >
                      <Trash2 class="size-4" aria-hidden="true" />
                      {{ t('admin.flags.ruleRemove') }}
                      <span class="sr-only">{{ scopeLabel(rule.scopeType) }}</span>
                    </Button>
                  </td>
                </tr>
              </tbody>
            </Table>

            <form
              v-if="canManage"
              class="grid gap-4 rounded-lg border border-border p-4"
              novalidate
              @submit.prevent="submitRule"
            >
              <h3 class="text-sm font-semibold">{{ t('admin.flags.ruleAdd') }}</h3>
              <div class="grid gap-4 sm:grid-cols-2">
                <div class="grid gap-2">
                  <Label for="rule-scope">{{ t('admin.flags.ruleScope') }}</Label>
                  <Select
                    id="rule-scope"
                    v-model="ruleForm.scopeType"
                    name="scopeType"
                    :options="scopeOptions"
                    :aria-label="t('admin.flags.ruleScope')"
                  />
                </div>
                <div v-if="ruleForm.scopeType !== 'global'" class="grid gap-2">
                  <Label for="rule-scope-id">{{ t('admin.flags.ruleScopeId') }}</Label>
                  <Input
                    id="rule-scope-id"
                    v-model="ruleForm.scopeId"
                    type="text"
                    name="scopeId"
                    class="font-mono"
                    autocomplete="off"
                    spellcheck="false"
                    :placeholder="t('admin.flags.ruleScopeIdPlaceholder')"
                  />
                </div>
                <div class="grid gap-2">
                  <Label for="rule-rollout">{{ t('admin.flags.ruleRollout') }}</Label>
                  <Input
                    id="rule-rollout"
                    v-model="ruleForm.rolloutPercentage"
                    type="number"
                    name="rolloutPercentage"
                    min="0"
                    max="100"
                    step="1"
                    inputmode="numeric"
                    :placeholder="t('admin.flags.ruleRolloutPlaceholder')"
                  />
                </div>
                <div class="flex items-center gap-3 pt-1 sm:pt-6">
                  <Switch id="rule-enabled" v-model="ruleForm.enabled" />
                  <Label for="rule-enabled">{{ t('admin.flags.ruleEnabled') }}</Label>
                </div>
              </div>
              <div class="flex justify-end">
                <Button type="submit" :disabled="ruleForm.processing">
                  <Plus class="size-4" aria-hidden="true" />
                  {{ ruleForm.processing ? t('admin.working') : t('admin.flags.ruleAdd') }}
                </Button>
              </div>
            </form>
          </template>
        </div>
        <template #footer>
          <Button variant="outline" @click="rulesOpen = false">{{ t('admin.close') }}</Button>
        </template>
      </Dialog>

      <!-- Experiment create / edit dialog -->
      <Dialog
        v-model:open="experimentDialogOpen"
        :title="
          experimentDialogMode === 'create'
            ? t('admin.flags.createExperiment')
            : t('admin.flags.editExperiment')
        "
        :description="
          experimentDialogMode === 'create'
            ? t('admin.flags.createExperimentDescription')
            : t('admin.flags.editExperimentDescription')
        "
        class="w-[min(44rem,calc(100vw-2rem))]"
      >
        <form class="grid gap-3" novalidate @submit.prevent="submitExperiment">
          <div v-if="experimentDialogMode === 'create'" class="grid gap-2">
            <Label for="experiment-key">{{ t('admin.flags.experimentKey') }}</Label>
            <Input
              id="experiment-key"
              v-model="experimentForm.experimentKey"
              type="text"
              name="experimentKey"
              class="font-mono"
              autocomplete="off"
              spellcheck="false"
              required
            />
            <p class="text-xs text-muted-foreground">{{ t('admin.flags.experimentKeyHint') }}</p>
          </div>
          <div v-else class="grid gap-1">
            <span class="text-sm font-medium">{{ t('admin.flags.experimentKey') }}</span>
            <code class="break-all font-mono text-xs">{{ experimentForm.experimentKey }}</code>
          </div>

          <div class="grid gap-2">
            <Label for="experiment-name">{{ t('admin.flags.name') }}</Label>
            <Input
              id="experiment-name"
              v-model="experimentForm.name"
              type="text"
              name="name"
              autocomplete="off"
              required
            />
          </div>

          <div class="grid gap-2">
            <Label for="experiment-description">{{ t('admin.flags.descriptionLabel') }}</Label>
            <textarea
              id="experiment-description"
              v-model="experimentForm.description"
              name="description"
              rows="2"
              :placeholder="t('admin.flags.descriptionOptional')"
              :class="TEXTAREA_CLASS"
            />
          </div>

          <div class="grid gap-4 sm:grid-cols-2">
            <div class="grid gap-2">
              <Label for="experiment-status">{{ t('admin.flags.status') }}</Label>
              <Select
                id="experiment-status"
                v-model="experimentForm.status"
                name="status"
                :options="statusOptions"
                :aria-label="t('admin.flags.status')"
              />
            </div>
            <div class="grid gap-2">
              <Label for="experiment-traffic">{{ t('admin.flags.traffic') }}</Label>
              <Input
                id="experiment-traffic"
                v-model="experimentForm.trafficPercentage"
                type="number"
                name="trafficPercentage"
                min="0"
                max="100"
                step="1"
                inputmode="numeric"
                :placeholder="t('admin.flags.rolloutHint')"
              />
            </div>
          </div>

          <div class="grid gap-2">
            <Label for="experiment-salt">{{ t('admin.flags.salt') }}</Label>
            <Input
              id="experiment-salt"
              v-model="experimentForm.salt"
              type="text"
              name="salt"
              class="font-mono"
              autocomplete="off"
              spellcheck="false"
              :placeholder="t('admin.flags.saltOptional')"
            />
          </div>

          <div class="grid gap-3 rounded-lg border border-border p-4">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <h3 class="text-sm font-semibold">{{ t('admin.flags.variants') }}</h3>
              <Button variant="outline" size="sm" @click="addVariant">
                <Plus class="size-4" aria-hidden="true" />
                {{ t('admin.flags.addVariant') }}
              </Button>
            </div>
            <div
              v-for="(variant, index) in variantDrafts"
              :key="index"
              class="grid gap-2 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_6rem_auto] sm:items-center"
            >
              <Input
                v-model="variant.key"
                type="text"
                :name="`variants.${index}.key`"
                class="font-mono"
                autocomplete="off"
                spellcheck="false"
                :aria-label="`${t('admin.flags.variantKey')} ${index + 1}`"
                :placeholder="t('admin.flags.variantKey')"
              />
              <Input
                v-model="variant.label"
                type="text"
                :name="`variants.${index}.label`"
                autocomplete="off"
                :aria-label="`${t('admin.flags.variantLabel')} ${index + 1}`"
                :placeholder="t('admin.flags.variantLabel')"
              />
              <Input
                v-model="variant.weight"
                type="number"
                :name="`variants.${index}.weight`"
                min="0"
                step="1"
                inputmode="numeric"
                :aria-label="`${t('admin.flags.variantWeight')} ${index + 1}`"
                :placeholder="t('admin.flags.variantWeight')"
              />
              <Button
                variant="outline"
                size="sm"
                :disabled="variantDrafts.length <= 1"
                :aria-label="`${t('admin.flags.removeVariant')} ${index + 1}`"
                @click="removeVariant(index)"
              >
                <Trash2 class="size-4" aria-hidden="true" />
              </Button>
            </div>
          </div>

          <p v-if="experimentError" class="text-sm font-medium text-destructive" role="alert">
            {{ experimentError }}
          </p>
        </form>
        <template #footer>
          <Button variant="outline" @click="experimentDialogOpen = false">
            {{ t('common.cancel') }}
          </Button>
          <Button :disabled="experimentForm.processing" @click="submitExperiment">
            {{
              experimentForm.processing
                ? t('admin.working')
                : experimentDialogMode === 'create'
                  ? t('admin.actions.create')
                  : t('admin.actions.save')
            }}
          </Button>
        </template>
      </Dialog>

      <!-- Experiment delete dialog -->
      <Dialog
        v-model:open="experimentDeleteOpen"
        :title="t('admin.flags.deleteExperiment')"
        :description="t('admin.flags.deleteExperiment')"
      >
        <p class="text-sm text-muted-foreground">
          {{
            t('admin.flags.deleteExperimentConfirm', {
              key: experimentDeleteTarget?.experimentKey ?? '',
            })
          }}
        </p>
        <p v-if="experimentDeleteError" class="text-sm font-medium text-destructive" role="alert">
          {{ experimentDeleteError }}
        </p>
        <template #footer>
          <Button variant="outline" @click="experimentDeleteOpen = false">
            {{ t('common.cancel') }}
          </Button>
          <Button
            variant="destructive"
            :disabled="experimentDeleteForm.processing"
            @click="confirmDeleteExperiment"
          >
            {{ t('admin.actions.delete') }}
          </Button>
        </template>
      </Dialog>

      <!-- Experiment results inspector dialog -->
      <Dialog
        v-model:open="resultsOpen"
        :title="t('admin.flags.resultsTitle')"
        :description="t('admin.flags.resultsDescription', { key: resultsKey ?? '' })"
        class="w-[min(52rem,calc(100vw-2rem))]"
      >
        <div class="grid gap-4">
          <div
            v-if="resultsLoading"
            class="flex items-center gap-2 text-sm text-muted-foreground"
            role="status"
          >
            <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
            {{ t('admin.flags.resultsLoading') }}
          </div>

          <p v-else-if="resultsFailed" class="text-sm font-medium text-destructive" role="alert">
            {{ t('admin.flags.resultsFailed') }}
          </p>

          <template v-else-if="resultsData">
            <div class="flex flex-wrap items-center gap-2">
              <Badge :variant="experimentStatusVariant(resultsData.status)">
                {{ statusLabel(resultsData.status) }}
              </Badge>
              <code class="font-mono text-xs text-muted-foreground">
                {{ resultsData.experimentKey }}
              </code>
            </div>

            <p v-if="!hasResultsData" class="text-sm text-muted-foreground">
              {{ t('admin.flags.resultsEmpty') }}
            </p>

            <template v-else>
              <dl class="grid gap-4 sm:grid-cols-2">
                <div class="grid gap-1 rounded-lg border border-border p-3">
                  <dt class="text-xs text-muted-foreground">
                    {{ t('admin.flags.resultsUniqueExposures') }}
                  </dt>
                  <dd class="text-lg font-semibold tabular-nums">
                    {{ formatNumber(resultsData.totalUniqueExposures) }}
                  </dd>
                </div>
                <div class="grid gap-1 rounded-lg border border-border p-3">
                  <dt class="text-xs text-muted-foreground">
                    {{ t('admin.flags.resultsTotalExposures') }}
                  </dt>
                  <dd class="text-lg font-semibold tabular-nums">
                    {{ formatNumber(resultsData.totalExposures) }}
                  </dd>
                </div>
              </dl>

              <div
                v-for="variant in resultsData.variants"
                :key="variant.variantKey"
                class="grid gap-3 rounded-lg border border-border p-4"
              >
                <div class="flex flex-wrap items-center justify-between gap-2">
                  <div class="grid gap-0.5">
                    <h3 class="text-sm font-semibold">{{ variant.label }}</h3>
                    <code class="font-mono text-xs text-muted-foreground">
                      {{ variant.variantKey }}
                    </code>
                  </div>
                  <Badge variant="outline">
                    {{ t('admin.flags.variantWeight') }}: {{ formatNumber(variant.weight) }}
                  </Badge>
                </div>
                <dl class="flex flex-wrap gap-x-6 gap-y-2 text-sm">
                  <div class="flex items-center gap-2">
                    <dt class="text-muted-foreground">
                      {{ t('admin.flags.resultsUniqueExposures') }}
                    </dt>
                    <dd class="font-medium tabular-nums">
                      {{ formatNumber(variant.uniqueExposures) }}
                    </dd>
                  </div>
                  <div class="flex items-center gap-2">
                    <dt class="text-muted-foreground">
                      {{ t('admin.flags.resultsTotalExposures') }}
                    </dt>
                    <dd class="font-medium tabular-nums">
                      {{ formatNumber(variant.totalExposures) }}
                    </dd>
                  </div>
                </dl>

                <p v-if="variant.outcomes.length === 0" class="text-sm text-muted-foreground">
                  {{ t('admin.flags.resultsNoOutcomes') }}
                </p>

                <Table
                  v-else
                  :caption="`${variant.label} ${t('admin.flags.resultsOutcomes')}`"
                >
                  <thead>
                    <tr>
                      <th scope="col">{{ t('admin.flags.resultsOutcomeKey') }}</th>
                      <th scope="col">
                        <span class="block text-end">
                          {{ t('admin.flags.resultsTotalOutcomes') }}
                        </span>
                      </th>
                      <th scope="col">
                        <span class="block text-end">{{ t('admin.flags.resultsConverted') }}</span>
                      </th>
                      <th scope="col">
                        <span class="block text-end">
                          {{ t('admin.flags.resultsConversionRate') }}
                        </span>
                      </th>
                      <th scope="col">
                        <span class="block text-end">{{ t('admin.flags.resultsSum') }}</span>
                      </th>
                      <th scope="col">
                        <span class="block text-end">{{ t('admin.flags.resultsAverage') }}</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="outcome in variant.outcomes" :key="outcome.outcomeKey">
                      <td>
                        <code class="font-mono text-xs">{{ outcome.outcomeKey }}</code>
                      </td>
                      <td class="text-end tabular-nums">
                        {{ formatNumber(outcome.totalOutcomes) }}
                      </td>
                      <td class="text-end tabular-nums">
                        {{ formatNumber(outcome.uniqueConvertedSubjects) }}
                      </td>
                      <td class="text-end tabular-nums">
                        {{ formatPercent(outcome.conversionRate) }}
                      </td>
                      <td class="text-end tabular-nums">{{ formatMetric(outcome.sumValue) }}</td>
                      <td class="text-end tabular-nums">{{ formatMetric(outcome.avgValue) }}</td>
                    </tr>
                  </tbody>
                </Table>
              </div>
            </template>
          </template>
        </div>
        <template #footer>
          <Button variant="outline" @click="resultsOpen = false">{{ t('admin.close') }}</Button>
        </template>
      </Dialog>
    </div>
  </AppLayout>
</template>

import { useRef, useState } from 'react';
import { Head, useForm } from '@inertiajs/react';
import {
  CircleCheck,
  Eye,
  Flag,
  FlaskConical,
  LoaderCircle,
  Pencil,
  Plus,
  Trash2,
  X,
} from 'lucide-react';
import {
  Alert,
  AlertDescription,
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Dialog,
  Input,
  Label,
  Select,
  Switch,
  Table,
  Tabs,
  type SelectOption,
  type TabItem,
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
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
  id: string;
  key: string;
  label: string;
  weight: string;
}

const TEXTAREA_CLASS =
  'flex min-h-20 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 md:text-sm';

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

export default function Flags(props: AdminFlagsPageProps) {
  const { t, formatDate, formatNumber } = useI18n();
  const { hasPermission } = useShell();

  const canManage = hasPermission('admin.flags.manage');
  const [activeTab, setActiveTab] = useState<string>('flags');
  const [notice, setNotice] = useState('');

  const tabs: TabItem[] = [
    { value: 'flags', label: t('admin.flags.tabs.flags') },
    { value: 'experiments', label: t('admin.flags.tabs.experiments') },
  ];

  const scopeOptions: SelectOption[] = [
    { value: 'global', label: t('admin.scope.global') },
    { value: 'account', label: t('admin.scope.account') },
    { value: 'user', label: t('admin.scope.user') },
  ];

  const statusOptions: SelectOption[] = [
    { value: 'draft', label: t('admin.status.draft') },
    { value: 'running', label: t('admin.status.running') },
    { value: 'paused', label: t('admin.status.paused') },
    { value: 'completed', label: t('admin.status.completed') },
  ];

  // -------------------------------------------------------------------------
  // Flags
  // -------------------------------------------------------------------------

  const [flagDialogOpen, setFlagDialogOpen] = useState(false);
  const [flagDialogMode, setFlagDialogMode] = useState<DialogMode>('create');
  const [editingFlagKey, setEditingFlagKey] = useState<string | null>(null);
  const [flagError, setFlagError] = useState('');
  const flagForm = useForm({
    flagKey: '',
    name: '',
    description: '',
    enabled: false,
    rolloutPercentage: '0',
    salt: '',
  });

  const [flagDeleteOpen, setFlagDeleteOpen] = useState(false);
  const [flagDeleteTarget, setFlagDeleteTarget] = useState<FeatureFlagDto | null>(null);
  const [flagDeleteError, setFlagDeleteError] = useState('');
  const flagDeleteForm = useForm({});

  function showNotice(message: string): void {
    setNotice(message);
  }

  function openCreateFlag(): void {
    setFlagDialogMode('create');
    setEditingFlagKey(null);
    setFlagError('');
    flagForm.clearErrors();
    flagForm.setData({
      flagKey: '',
      name: '',
      description: '',
      enabled: false,
      rolloutPercentage: '0',
      salt: '',
    });
    setFlagDialogOpen(true);
  }

  function openEditFlag(flag: FeatureFlagDto): void {
    setFlagDialogMode('edit');
    setEditingFlagKey(flag.flagKey);
    setFlagError('');
    flagForm.clearErrors();
    flagForm.setData({
      flagKey: flag.flagKey,
      name: flag.name,
      description: flag.description ?? '',
      enabled: flag.enabled,
      rolloutPercentage: String(flag.rolloutPercentage),
      salt: flag.salt,
    });
    setFlagDialogOpen(true);
  }

  function submitFlag(): void {
    setFlagError('');
    const key = flagForm.data.flagKey.trim();
    if (flagDialogMode === 'create' && key === '') {
      setFlagError(t('admin.flags.flagInvalid'));
      return;
    }
    const name = flagForm.data.name.trim();
    const rollout = Number(flagForm.data.rolloutPercentage);
    if (name === '' || !Number.isInteger(rollout) || rollout < 0 || rollout > 100) {
      setFlagError(t('admin.flags.flagInvalid'));
      return;
    }
    const description = flagForm.data.description.trim();
    const salt = flagForm.data.salt.trim();

    if (flagDialogMode === 'create') {
      const payload: CreateFlagInput = {
        flagKey: key,
        name,
        description: description === '' ? null : description,
        enabled: flagForm.data.enabled,
        rolloutPercentage: rollout,
        salt: salt === '' ? null : salt,
      };
      flagForm.transform(() => payload);
      flagForm.post('/admin/flags', {
        preserveScroll: true,
        onSuccess: () => {
          setFlagDialogOpen(false);
          showNotice(t('admin.flags.flagSaved'));
        },
        onError: () => {
          setFlagError(t('admin.error'));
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
      enabled: flagForm.data.enabled,
      rolloutPercentage: rollout,
      salt: salt === '' ? null : salt,
    };
    flagForm.transform(() => payload);
    flagForm.put(`/admin/flags/${encodeURIComponent(editingKey)}`, {
      preserveScroll: true,
      onSuccess: () => {
        setFlagDialogOpen(false);
        showNotice(t('admin.flags.flagSaved'));
      },
      onError: () => {
        setFlagError(t('admin.error'));
      },
    });
  }

  function askDeleteFlag(flag: FeatureFlagDto): void {
    setFlagDeleteError('');
    setFlagDeleteTarget(flag);
    setFlagDeleteOpen(true);
  }

  function confirmDeleteFlag(): void {
    const target = flagDeleteTarget;
    if (!target) {
      return;
    }
    setFlagDeleteError('');
    flagDeleteForm.delete(`/admin/flags/${encodeURIComponent(target.flagKey)}`, {
      preserveScroll: true,
      onSuccess: () => {
        setFlagDeleteOpen(false);
        if (rulesKey === target.flagKey) {
          setRulesOpen(false);
          setRulesKey(null);
        }
        showNotice(t('admin.flags.flagDeleted'));
      },
      onError: () => {
        setFlagDeleteError(t('admin.error'));
      },
    });
  }

  // -------------------------------------------------------------------------
  // Flag rules
  // -------------------------------------------------------------------------

  const [rulesOpen, setRulesOpen] = useState(false);
  const [rulesKey, setRulesKey] = useState<string | null>(null);
  const [ruleError, setRuleError] = useState('');
  const [ruleSuccess, setRuleSuccess] = useState('');
  const [removingRuleId, setRemovingRuleId] = useState<string | null>(null);

  const ruleForm = useForm({
    scopeType: 'global',
    scopeId: '',
    enabled: true,
    rolloutPercentage: '',
  });
  const ruleDeleteForm = useForm({});

  const activeRulesFlag =
    props.flags.find((flag) => flag.flagKey === rulesKey) ?? null;

  function openRules(flag: FeatureFlagDto): void {
    setRulesKey(flag.flagKey);
    setRuleError('');
    setRuleSuccess('');
    setRemovingRuleId(null);
    ruleForm.clearErrors();
    ruleForm.setData({
      scopeType: 'global',
      scopeId: '',
      enabled: true,
      rolloutPercentage: '',
    });
    setRulesOpen(true);
  }

  function submitRule(): void {
    const flagKey = rulesKey;
    if (flagKey === null) {
      return;
    }
    setRuleError('');
    setRuleSuccess('');
    const scopeType = ruleForm.data.scopeType as FlagScopeType;
    const scopeId = scopeType === 'global' ? null : ruleForm.data.scopeId.trim();
    if (scopeType !== 'global' && (scopeId === null || scopeId === '')) {
      setRuleError(t('admin.flags.ruleScopeIdRequired'));
      return;
    }
    const rawRollout = ruleForm.data.rolloutPercentage.trim();
    let rolloutPercentage: number | null = null;
    if (rawRollout !== '') {
      const parsed = Number(rawRollout);
      if (!Number.isInteger(parsed) || parsed < 0 || parsed > 100) {
        setRuleError(t('admin.flags.ruleRolloutInvalid'));
        return;
      }
      rolloutPercentage = parsed;
    }
    const payload: UpsertFlagRuleInput = {
      scopeType,
      scopeId,
      enabled: ruleForm.data.enabled,
      rolloutPercentage,
    };
    ruleForm.transform(() => payload);
    ruleForm.post(`/admin/flags/${encodeURIComponent(flagKey)}/rules`, {
      preserveScroll: true,
      preserveState: true,
      onSuccess: () => {
        ruleForm.setData((previous) => ({ ...previous, scopeId: '', rolloutPercentage: '' }));
        setRemovingRuleId(null);
        setRuleSuccess(t('admin.flags.ruleAdded'));
      },
      onError: () => {
        setRuleError(t('admin.error'));
      },
    });
  }

  function askRemoveRule(ruleId: string): void {
    setRuleError('');
    setRuleSuccess('');
    setRemovingRuleId(ruleId);
  }

  function cancelRemoveRule(): void {
    setRemovingRuleId(null);
  }

  function confirmRemoveRule(flagKey: string, ruleId: string): void {
    setRuleError('');
    setRuleSuccess('');
    ruleDeleteForm.delete(
      `/admin/flags/${encodeURIComponent(flagKey)}/rules/${encodeURIComponent(ruleId)}`,
      {
        preserveScroll: true,
        preserveState: true,
        onSuccess: () => {
          setRemovingRuleId(null);
          setRuleSuccess(t('admin.flags.ruleRemoved'));
        },
        onError: () => {
          setRuleError(t('admin.error'));
        },
      },
    );
  }

  // -------------------------------------------------------------------------
  // Experiments
  // -------------------------------------------------------------------------

  const [experimentDialogOpen, setExperimentDialogOpen] = useState(false);
  const [experimentDialogMode, setExperimentDialogMode] = useState<DialogMode>('create');
  const [editingExperimentKey, setEditingExperimentKey] = useState<string | null>(null);
  const [experimentError, setExperimentError] = useState('');
  const [variantDrafts, setVariantDrafts] = useState<VariantDraft[]>([]);
  const variantIdCounter = useRef(0);

  function nextVariantId(): string {
    variantIdCounter.current += 1;
    return `variant-${variantIdCounter.current}`;
  }

  const experimentForm = useForm({
    experimentKey: '',
    name: '',
    description: '',
    status: 'draft',
    trafficPercentage: '100',
    salt: '',
  });

  const [experimentDeleteOpen, setExperimentDeleteOpen] = useState(false);
  const [experimentDeleteTarget, setExperimentDeleteTarget] = useState<ExperimentDto | null>(
    null,
  );
  const [experimentDeleteError, setExperimentDeleteError] = useState('');
  const experimentDeleteForm = useForm({});

  function openCreateExperiment(): void {
    setExperimentDialogMode('create');
    setEditingExperimentKey(null);
    setExperimentError('');
    experimentForm.clearErrors();
    experimentForm.setData({
      experimentKey: '',
      name: '',
      description: '',
      status: 'draft',
      trafficPercentage: '100',
      salt: '',
    });
    setVariantDrafts([
      {
        id: nextVariantId(),
        key: 'control',
        label: t('admin.flags.defaultVariantControl'),
        weight: '1',
      },
      {
        id: nextVariantId(),
        key: 'treatment',
        label: t('admin.flags.defaultVariantTreatment'),
        weight: '1',
      },
    ]);
    setExperimentDialogOpen(true);
  }

  function openEditExperiment(experiment: ExperimentDto): void {
    setExperimentDialogMode('edit');
    setEditingExperimentKey(experiment.experimentKey);
    setExperimentError('');
    experimentForm.clearErrors();
    experimentForm.setData({
      experimentKey: experiment.experimentKey,
      name: experiment.name,
      description: experiment.description ?? '',
      status: experiment.status,
      trafficPercentage: String(experiment.trafficPercentage),
      salt: experiment.salt,
    });
    const drafts = experiment.variants.map((variant) => ({
      id: nextVariantId(),
      key: variant.key,
      label: variant.label,
      weight: String(variant.weight),
    }));
    setVariantDrafts(
      drafts.length > 0 ? drafts : [{ id: nextVariantId(), key: '', label: '', weight: '1' }],
    );
    setExperimentDialogOpen(true);
  }

  function addVariant(): void {
    setVariantDrafts((current) => [
      ...current,
      { id: nextVariantId(), key: '', label: '', weight: '1' },
    ]);
  }

  function removeVariant(index: number): void {
    setVariantDrafts((current) =>
      current.length <= 1 ? current : current.filter((_, position) => position !== index),
    );
  }

  function updateVariant(index: number, field: 'key' | 'label' | 'weight', value: string): void {
    setVariantDrafts((current) =>
      current.map((draft, position) =>
        position === index ? { ...draft, [field]: value } : draft,
      ),
    );
  }

  function submitExperiment(): void {
    setExperimentError('');
    const variants: ExperimentVariant[] = [];
    for (const draft of variantDrafts) {
      const key = draft.key.trim();
      const label = draft.label.trim();
      const weight = Number(draft.weight);
      if (key === '' || label === '' || !Number.isInteger(weight) || weight < 0) {
        setExperimentError(t('admin.flags.variantInvalid'));
        return;
      }
      variants.push({ key, label, weight });
    }
    if (variants.length === 0) {
      setExperimentError(t('admin.flags.experimentInvalid'));
      return;
    }
    const experimentKey = experimentForm.data.experimentKey.trim();
    const name = experimentForm.data.name.trim();
    const traffic = Number(experimentForm.data.trafficPercentage);
    if (
      name === '' ||
      (experimentDialogMode === 'create' && experimentKey === '') ||
      !Number.isInteger(traffic) ||
      traffic < 0 ||
      traffic > 100
    ) {
      setExperimentError(t('admin.flags.experimentInvalid'));
      return;
    }
    const description = experimentForm.data.description.trim();
    const salt = experimentForm.data.salt.trim();
    const status = experimentForm.data.status as ExperimentStatus;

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
      experimentForm.transform(() => payload);
      experimentForm.post('/admin/experiments', {
        preserveScroll: true,
        onSuccess: () => {
          setExperimentDialogOpen(false);
          showNotice(t('admin.flags.experimentSaved'));
        },
        onError: () => {
          setExperimentError(t('admin.error'));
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
    experimentForm.transform(() => payload);
    experimentForm.put(`/admin/experiments/${encodeURIComponent(editingKey)}`, {
      preserveScroll: true,
      onSuccess: () => {
        setExperimentDialogOpen(false);
        showNotice(t('admin.flags.experimentSaved'));
      },
      onError: () => {
        setExperimentError(t('admin.error'));
      },
    });
  }

  function askDeleteExperiment(experiment: ExperimentDto): void {
    setExperimentDeleteError('');
    setExperimentDeleteTarget(experiment);
    setExperimentDeleteOpen(true);
  }

  function confirmDeleteExperiment(): void {
    const target = experimentDeleteTarget;
    if (!target) {
      return;
    }
    setExperimentDeleteError('');
    experimentDeleteForm.delete(
      `/admin/experiments/${encodeURIComponent(target.experimentKey)}`,
      {
        preserveScroll: true,
        onSuccess: () => {
          setExperimentDeleteOpen(false);
          showNotice(t('admin.flags.experimentDeleted'));
        },
        onError: () => {
          setExperimentDeleteError(t('admin.error'));
        },
      },
    );
  }

  // -------------------------------------------------------------------------
  // Experiment results inspector
  // -------------------------------------------------------------------------

  const [resultsOpen, setResultsOpen] = useState(false);
  const [resultsKey, setResultsKey] = useState<string | null>(null);
  const [resultsData, setResultsData] = useState<ExperimentResultsDto | null>(null);
  const [resultsLoading, setResultsLoading] = useState(false);
  const [resultsFailed, setResultsFailed] = useState(false);
  const resultsRequestId = useRef(0);

  async function openResults(experimentKey: string): Promise<void> {
    resultsRequestId.current += 1;
    const requestId = resultsRequestId.current;
    setResultsKey(experimentKey);
    setResultsOpen(true);
    setResultsData(null);
    setResultsFailed(false);
    setResultsLoading(true);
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
      if (requestId === resultsRequestId.current) {
        setResultsData(payload);
      }
    } catch {
      if (requestId === resultsRequestId.current) {
        setResultsFailed(true);
      }
    } finally {
      if (requestId === resultsRequestId.current) {
        setResultsLoading(false);
      }
    }
  }

  const hasResultsData = (() => {
    if (!resultsData) {
      return false;
    }
    return (
      resultsData.totalExposures > 0 ||
      resultsData.variants.some((variant) => variant.outcomes.length > 0)
    );
  })();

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
    return value === null
      ? t('admin.dash')
      : formatNumber(value, { maximumFractionDigits: 2 });
  }

  const flagsPanel = (
    <Card>
      <CardHeader>
        <CardTitle as="h2" className="flex items-center gap-2">
          <Flag className="size-4 text-muted-foreground" aria-hidden="true" />
          {t('admin.flags.captionFlags')}
        </CardTitle>
        <CardDescription className="tabular-nums">
          {t('admin.pagination.total', { total: formatNumber(props.flags.length) })}
        </CardDescription>
      </CardHeader>

      <CardContent>
        {props.flags.length === 0 ? (
          <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
            <Flag className="size-6 text-muted-foreground" aria-hidden="true" />
            <p className="text-sm font-medium">{t('admin.flags.emptyFlags')}</p>
            <p className="text-sm text-muted-foreground">
              {t('admin.flags.emptyFlagsHint')}
            </p>
          </div>
        ) : (
          <Table caption={t('admin.flags.captionFlags')}>
            <thead>
              <tr>
                <th scope="col">{t('admin.flags.key')}</th>
                <th scope="col">{t('admin.flags.name')}</th>
                <th scope="col">{t('admin.flags.enabled')}</th>
                <th scope="col">
                  <span className="block text-end">{t('admin.flags.rollout')}</span>
                </th>
                <th scope="col">
                  <span className="block text-end">{t('admin.flags.rulesCount')}</span>
                </th>
                <th scope="col">{t('admin.flags.updatedAt')}</th>
                <th scope="col">
                  <span className="sr-only">{t('common.actions')}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {props.flags.map((flag) => (
                <tr key={flag.id}>
                  <td>
                    <code className="break-all font-mono text-xs">{flag.flagKey}</code>
                  </td>
                  <td>
                    <div className="grid gap-0.5">
                      <span className="font-medium">{flag.name}</span>
                      {flag.description ? (
                        <span className="text-xs text-muted-foreground">
                          {flag.description}
                        </span>
                      ) : null}
                    </div>
                  </td>
                  <td>
                    <Badge variant={flag.enabled ? 'success' : 'outline'}>
                      {flag.enabled ? t('admin.flags.enabled') : t('admin.flags.disabled')}
                    </Badge>
                  </td>
                  <td className="text-end tabular-nums">
                    {formatNumber(flag.rolloutPercentage)}%
                  </td>
                  <td className="text-end tabular-nums">{formatNumber(flag.rules.length)}</td>
                  <td className="whitespace-nowrap tabular-nums">
                    {formatDate(flag.updatedAt) || t('admin.dash')}
                  </td>
                  <td>
                    <div className="flex flex-wrap items-center justify-end gap-1">
                      <Button variant="outline" size="sm" onClick={() => openRules(flag)}>
                        {t('admin.actions.rules')}
                        <span className="sr-only">{flag.flagKey}</span>
                      </Button>
                      {canManage ? (
                        <>
                          <Button variant="ghost" size="sm" onClick={() => openEditFlag(flag)}>
                            <Pencil className="size-4" aria-hidden="true" />
                            {t('admin.actions.edit')}
                            <span className="sr-only">{flag.flagKey}</span>
                          </Button>
                          <Button variant="ghost" size="sm" onClick={() => askDeleteFlag(flag)}>
                            <Trash2 className="size-4" aria-hidden="true" />
                            {t('admin.actions.delete')}
                            <span className="sr-only">{flag.flagKey}</span>
                          </Button>
                        </>
                      ) : null}
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </Table>
        )}
      </CardContent>
    </Card>
  );

  const experimentsPanel = (
    <Card>
      <CardHeader>
        <CardTitle as="h2" className="flex items-center gap-2">
          <FlaskConical className="size-4 text-muted-foreground" aria-hidden="true" />
          {t('admin.flags.captionExperiments')}
        </CardTitle>
        <CardDescription className="tabular-nums">
          {t('admin.pagination.total', { total: formatNumber(props.experiments.length) })}
        </CardDescription>
      </CardHeader>

      <CardContent>
        {props.experiments.length === 0 ? (
          <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-10 text-center">
            <FlaskConical className="size-6 text-muted-foreground" aria-hidden="true" />
            <p className="text-sm font-medium">{t('admin.flags.emptyExperiments')}</p>
            <p className="text-sm text-muted-foreground">
              {t('admin.flags.emptyExperimentsHint')}
            </p>
          </div>
        ) : (
          <Table caption={t('admin.flags.captionExperiments')}>
            <thead>
              <tr>
                <th scope="col">{t('admin.flags.key')}</th>
                <th scope="col">{t('admin.flags.name')}</th>
                <th scope="col">{t('admin.flags.status')}</th>
                <th scope="col">
                  <span className="block text-end">{t('admin.flags.traffic')}</span>
                </th>
                <th scope="col">{t('admin.flags.variants')}</th>
                <th scope="col">{t('admin.flags.updatedAt')}</th>
                <th scope="col">
                  <span className="sr-only">{t('common.actions')}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {props.experiments.map((experiment) => (
                <tr key={experiment.id}>
                  <td>
                    <code className="break-all font-mono text-xs">
                      {experiment.experimentKey}
                    </code>
                  </td>
                  <td>
                    <div className="grid gap-0.5">
                      <span className="font-medium">{experiment.name}</span>
                      {experiment.description ? (
                        <span className="text-xs text-muted-foreground">
                          {experiment.description}
                        </span>
                      ) : null}
                    </div>
                  </td>
                  <td>
                    <Badge variant={experimentStatusVariant(experiment.status)}>
                      {statusLabel(experiment.status)}
                    </Badge>
                  </td>
                  <td className="text-end tabular-nums">
                    {formatNumber(experiment.trafficPercentage)}%
                  </td>
                  <td>
                    <span className="text-xs text-muted-foreground">
                      {variantsLabel(experiment.variants)}
                    </span>
                  </td>
                  <td className="whitespace-nowrap tabular-nums">
                    {formatDate(experiment.updatedAt) || t('admin.dash')}
                  </td>
                  <td>
                    <div className="flex flex-wrap items-center justify-end gap-1">
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={() => {
                          void openResults(experiment.experimentKey);
                        }}
                      >
                        <Eye className="size-4" aria-hidden="true" />
                        {t('admin.actions.results')}
                        <span className="sr-only">{experiment.experimentKey}</span>
                      </Button>
                      {canManage ? (
                        <>
                          <Button
                            variant="ghost"
                            size="sm"
                            onClick={() => openEditExperiment(experiment)}
                          >
                            <Pencil className="size-4" aria-hidden="true" />
                            {t('admin.actions.edit')}
                            <span className="sr-only">{experiment.experimentKey}</span>
                          </Button>
                          <Button
                            variant="ghost"
                            size="sm"
                            onClick={() => askDeleteExperiment(experiment)}
                          >
                            <Trash2 className="size-4" aria-hidden="true" />
                            {t('admin.actions.delete')}
                            <span className="sr-only">{experiment.experimentKey}</span>
                          </Button>
                        </>
                      ) : null}
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </Table>
        )}
      </CardContent>
    </Card>
  );

  return (
    <AppLayout>
      <Head title={t('admin.flags.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">{t('admin.flags.title')}</h1>
            <p className="text-sm text-muted-foreground">{t('admin.flags.description')}</p>
          </div>
          {canManage ? (
            <div className="flex flex-wrap items-center gap-2">
              <Button onClick={openCreateFlag}>
                <Plus className="size-4" aria-hidden="true" />
                {t('admin.flags.createFlag')}
              </Button>
              <Button variant="outline" onClick={openCreateExperiment}>
                <Plus className="size-4" aria-hidden="true" />
                {t('admin.flags.createExperiment')}
              </Button>
            </div>
          ) : null}
        </header>

        {!canManage ? (
          <p className="text-sm text-muted-foreground">{t('admin.flags.manageDenied')}</p>
        ) : null}

        {notice ? (
          <Alert variant="success" role="status">
            <CircleCheck className="mt-0.5 size-5 shrink-0 text-success" aria-hidden="true" />
            <AlertDescription className="flex-1 text-foreground/90">{notice}</AlertDescription>
            <Button
              variant="ghost"
              size="sm"
              aria-label={t('admin.close')}
              onClick={() => setNotice('')}
            >
              <X className="size-4" aria-hidden="true" />
            </Button>
          </Alert>
        ) : null}

        <Tabs
          value={activeTab}
          onValueChange={setActiveTab}
          tabs={tabs}
          panels={{ flags: flagsPanel, experiments: experimentsPanel }}
        />

        {/* Flag create / edit dialog */}
        <Dialog
          open={flagDialogOpen}
          onOpenChange={setFlagDialogOpen}
          title={
            flagDialogMode === 'create'
              ? t('admin.flags.createFlag')
              : t('admin.flags.editFlag')
          }
          description={
            flagDialogMode === 'create'
              ? t('admin.flags.createFlagDescription')
              : t('admin.flags.editFlagDescription')
          }
          footer={
            <>
              <Button variant="outline" onClick={() => setFlagDialogOpen(false)}>
                {t('common.cancel')}
              </Button>
              <Button disabled={flagForm.processing} onClick={submitFlag}>
                {flagForm.processing
                  ? t('admin.working')
                  : flagDialogMode === 'create'
                    ? t('admin.actions.create')
                    : t('admin.actions.save')}
              </Button>
            </>
          }
        >
          <form
            className="grid gap-3"
            noValidate
            onSubmit={(event) => {
              event.preventDefault();
              submitFlag();
            }}
          >
            {flagDialogMode === 'create' ? (
              <div className="grid gap-2">
                <Label htmlFor="flag-key">{t('admin.flags.key')}</Label>
                <Input
                  id="flag-key"
                  value={flagForm.data.flagKey}
                  onChange={(event) => flagForm.setData('flagKey', event.target.value)}
                  type="text"
                  name="flagKey"
                  className="font-mono"
                  autoComplete="off"
                  spellCheck={false}
                  required
                />
                <p className="text-xs text-muted-foreground">{t('admin.flags.flagKeyHint')}</p>
              </div>
            ) : (
              <div className="grid gap-1">
                <span className="text-sm font-medium">{t('admin.flags.key')}</span>
                <code className="break-all font-mono text-xs">{flagForm.data.flagKey}</code>
              </div>
            )}

            <div className="grid gap-2">
              <Label htmlFor="flag-name">{t('admin.flags.name')}</Label>
              <Input
                id="flag-name"
                value={flagForm.data.name}
                onChange={(event) => flagForm.setData('name', event.target.value)}
                type="text"
                name="name"
                autoComplete="off"
                required
              />
            </div>

            <div className="grid gap-2">
              <Label htmlFor="flag-description">{t('admin.flags.descriptionLabel')}</Label>
              <textarea
                id="flag-description"
                value={flagForm.data.description}
                onChange={(event) => flagForm.setData('description', event.target.value)}
                name="description"
                rows={2}
                placeholder={t('admin.flags.descriptionOptional')}
                className={TEXTAREA_CLASS}
              />
            </div>

            <div className="flex items-center gap-3">
              <Switch
                id="flag-enabled"
                checked={flagForm.data.enabled}
                onCheckedChange={(checked) => flagForm.setData('enabled', checked)}
              />
              <Label htmlFor="flag-enabled">{t('admin.flags.enabled')}</Label>
            </div>

            <div className="grid gap-2">
              <Label htmlFor="flag-rollout">{t('admin.flags.rollout')}</Label>
              <Input
                id="flag-rollout"
                value={flagForm.data.rolloutPercentage}
                onChange={(event) => flagForm.setData('rolloutPercentage', event.target.value)}
                type="number"
                name="rolloutPercentage"
                min={0}
                max={100}
                step={1}
                inputMode="numeric"
                placeholder={t('admin.flags.rolloutHint')}
              />
            </div>

            <div className="grid gap-2">
              <Label htmlFor="flag-salt">{t('admin.flags.salt')}</Label>
              <Input
                id="flag-salt"
                value={flagForm.data.salt}
                onChange={(event) => flagForm.setData('salt', event.target.value)}
                type="text"
                name="salt"
                className="font-mono"
                autoComplete="off"
                spellCheck={false}
                placeholder={t('admin.flags.saltOptional')}
              />
            </div>

            {flagError ? (
              <p className="text-sm font-medium text-destructive" role="alert">
                {flagError}
              </p>
            ) : null}
          </form>
        </Dialog>

        {/* Flag delete dialog */}
        <Dialog
          open={flagDeleteOpen}
          onOpenChange={setFlagDeleteOpen}
          title={t('admin.flags.deleteFlag')}
          description={t('admin.flags.deleteFlag')}
          footer={
            <>
              <Button variant="outline" onClick={() => setFlagDeleteOpen(false)}>
                {t('common.cancel')}
              </Button>
              <Button
                variant="destructive"
                disabled={flagDeleteForm.processing}
                onClick={confirmDeleteFlag}
              >
                {t('admin.actions.delete')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">
            {t('admin.flags.deleteFlagConfirm', {
              key: flagDeleteTarget?.flagKey ?? '',
              count: flagDeleteTarget?.rules.length ?? 0,
            })}
          </p>
          {flagDeleteError ? (
            <p className="text-sm font-medium text-destructive" role="alert">
              {flagDeleteError}
            </p>
          ) : null}
        </Dialog>

        {/* Flag rules dialog */}
        <Dialog
          open={rulesOpen}
          onOpenChange={setRulesOpen}
          title={t('admin.flags.rulesTitle')}
          description={
            activeRulesFlag
              ? t('admin.flags.rulesDescription', { key: activeRulesFlag.flagKey })
              : ''
          }
          className="w-[min(48rem,calc(100vw-2rem))]"
          footer={
            <Button variant="outline" onClick={() => setRulesOpen(false)}>
              {t('admin.close')}
            </Button>
          }
        >
          <div className="grid gap-4">
            {ruleSuccess ? (
              <p className="text-sm font-medium text-success" role="status">
                {ruleSuccess}
              </p>
            ) : null}
            {ruleError ? (
              <p className="text-sm font-medium text-destructive" role="alert">
                {ruleError}
              </p>
            ) : null}

            {activeRulesFlag ? (
              <>
                {activeRulesFlag.rules.length === 0 ? (
                  <p className="text-sm text-muted-foreground">
                    {t('admin.flags.rulesEmpty')}
                  </p>
                ) : (
                  <Table caption={t('admin.flags.rulesCaption')}>
                    <thead>
                      <tr>
                        <th scope="col">{t('admin.flags.ruleScope')}</th>
                        <th scope="col">{t('admin.flags.ruleScopeId')}</th>
                        <th scope="col">{t('admin.flags.enabled')}</th>
                        <th scope="col">
                          <span className="block text-end">{t('admin.flags.ruleRollout')}</span>
                        </th>
                        {canManage ? (
                          <th scope="col">
                            <span className="sr-only">{t('common.actions')}</span>
                          </th>
                        ) : null}
                      </tr>
                    </thead>
                    <tbody>
                      {activeRulesFlag.rules.map((rule) => (
                        <tr key={rule.id}>
                          <td>
                            <Badge variant="outline">{scopeLabel(rule.scopeType)}</Badge>
                          </td>
                          <td>
                            {rule.scopeId ? (
                              <code className="break-all font-mono text-xs">
                                {rule.scopeId}
                              </code>
                            ) : (
                              <span className="text-muted-foreground">{t('admin.dash')}</span>
                            )}
                          </td>
                          <td>
                            <Badge variant={rule.enabled ? 'success' : 'outline'}>
                              {rule.enabled
                                ? t('admin.flags.enabled')
                                : t('admin.flags.disabled')}
                            </Badge>
                          </td>
                          <td className="text-end tabular-nums">
                            {rule.rolloutPercentage === null
                              ? t('admin.dash')
                              : `${formatNumber(rule.rolloutPercentage)}%`}
                          </td>
                          {canManage ? (
                            <td className="text-end">
                              {removingRuleId === rule.id ? (
                                <div className="flex flex-col items-end gap-1">
                                  <p className="text-xs text-muted-foreground">
                                    {t('admin.flags.ruleRemoveConfirm', {
                                      scope: scopeLabel(rule.scopeType),
                                    })}
                                  </p>
                                  <div className="flex flex-wrap justify-end gap-1">
                                    <Button
                                      variant="outline"
                                      size="sm"
                                      onClick={cancelRemoveRule}
                                    >
                                      {t('common.cancel')}
                                    </Button>
                                    <Button
                                      variant="destructive"
                                      size="sm"
                                      disabled={ruleDeleteForm.processing}
                                      onClick={() =>
                                        confirmRemoveRule(activeRulesFlag.flagKey, rule.id)
                                      }
                                    >
                                      {t('common.remove')}
                                    </Button>
                                  </div>
                                </div>
                              ) : (
                                <Button
                                  variant="ghost"
                                  size="sm"
                                  onClick={() => askRemoveRule(rule.id)}
                                >
                                  <Trash2 className="size-4" aria-hidden="true" />
                                  {t('admin.flags.ruleRemove')}
                                  <span className="sr-only">{scopeLabel(rule.scopeType)}</span>
                                </Button>
                              )}
                            </td>
                          ) : null}
                        </tr>
                      ))}
                    </tbody>
                  </Table>
                )}

                {canManage ? (
                  <form
                    className="grid gap-4 rounded-lg border border-border p-4"
                    noValidate
                    onSubmit={(event) => {
                      event.preventDefault();
                      submitRule();
                    }}
                  >
                    <h3 className="text-sm font-semibold">{t('admin.flags.ruleAdd')}</h3>
                    <div className="grid gap-4 sm:grid-cols-2">
                      <div className="grid gap-2">
                        <Label htmlFor="rule-scope">{t('admin.flags.ruleScope')}</Label>
                        <Select
                          id="rule-scope"
                          value={ruleForm.data.scopeType}
                          onValueChange={(value) => ruleForm.setData('scopeType', value)}
                          name="scopeType"
                          options={scopeOptions}
                          ariaLabel={t('admin.flags.ruleScope')}
                        />
                      </div>
                      {ruleForm.data.scopeType !== 'global' ? (
                        <div className="grid gap-2">
                          <Label htmlFor="rule-scope-id">{t('admin.flags.ruleScopeId')}</Label>
                          <Input
                            id="rule-scope-id"
                            value={ruleForm.data.scopeId}
                            onChange={(event) => ruleForm.setData('scopeId', event.target.value)}
                            type="text"
                            name="scopeId"
                            className="font-mono"
                            autoComplete="off"
                            spellCheck={false}
                            placeholder={t('admin.flags.ruleScopeIdPlaceholder')}
                          />
                        </div>
                      ) : null}
                      <div className="grid gap-2">
                        <Label htmlFor="rule-rollout">{t('admin.flags.ruleRollout')}</Label>
                        <Input
                          id="rule-rollout"
                          value={ruleForm.data.rolloutPercentage}
                          onChange={(event) =>
                            ruleForm.setData('rolloutPercentage', event.target.value)
                          }
                          type="number"
                          name="rolloutPercentage"
                          min={0}
                          max={100}
                          step={1}
                          inputMode="numeric"
                          placeholder={t('admin.flags.ruleRolloutPlaceholder')}
                        />
                      </div>
                      <div className="flex items-center gap-3 pt-1 sm:pt-6">
                        <Switch
                          id="rule-enabled"
                          checked={ruleForm.data.enabled}
                          onCheckedChange={(checked) => ruleForm.setData('enabled', checked)}
                        />
                        <Label htmlFor="rule-enabled">{t('admin.flags.ruleEnabled')}</Label>
                      </div>
                    </div>
                    <div className="flex justify-end">
                      <Button type="submit" disabled={ruleForm.processing}>
                        <Plus className="size-4" aria-hidden="true" />
                        {ruleForm.processing ? t('admin.working') : t('admin.flags.ruleAdd')}
                      </Button>
                    </div>
                  </form>
                ) : null}
              </>
            ) : null}
          </div>
        </Dialog>

        {/* Experiment create / edit dialog */}
        <Dialog
          open={experimentDialogOpen}
          onOpenChange={setExperimentDialogOpen}
          title={
            experimentDialogMode === 'create'
              ? t('admin.flags.createExperiment')
              : t('admin.flags.editExperiment')
          }
          description={
            experimentDialogMode === 'create'
              ? t('admin.flags.createExperimentDescription')
              : t('admin.flags.editExperimentDescription')
          }
          className="w-[min(44rem,calc(100vw-2rem))]"
          footer={
            <>
              <Button variant="outline" onClick={() => setExperimentDialogOpen(false)}>
                {t('common.cancel')}
              </Button>
              <Button disabled={experimentForm.processing} onClick={submitExperiment}>
                {experimentForm.processing
                  ? t('admin.working')
                  : experimentDialogMode === 'create'
                    ? t('admin.actions.create')
                    : t('admin.actions.save')}
              </Button>
            </>
          }
        >
          <form
            className="grid gap-3"
            noValidate
            onSubmit={(event) => {
              event.preventDefault();
              submitExperiment();
            }}
          >
            {experimentDialogMode === 'create' ? (
              <div className="grid gap-2">
                <Label htmlFor="experiment-key">{t('admin.flags.experimentKey')}</Label>
                <Input
                  id="experiment-key"
                  value={experimentForm.data.experimentKey}
                  onChange={(event) =>
                    experimentForm.setData('experimentKey', event.target.value)
                  }
                  type="text"
                  name="experimentKey"
                  className="font-mono"
                  autoComplete="off"
                  spellCheck={false}
                  required
                />
                <p className="text-xs text-muted-foreground">
                  {t('admin.flags.experimentKeyHint')}
                </p>
              </div>
            ) : (
              <div className="grid gap-1">
                <span className="text-sm font-medium">{t('admin.flags.experimentKey')}</span>
                <code className="break-all font-mono text-xs">
                  {experimentForm.data.experimentKey}
                </code>
              </div>
            )}

            <div className="grid gap-2">
              <Label htmlFor="experiment-name">{t('admin.flags.name')}</Label>
              <Input
                id="experiment-name"
                value={experimentForm.data.name}
                onChange={(event) => experimentForm.setData('name', event.target.value)}
                type="text"
                name="name"
                autoComplete="off"
                required
              />
            </div>

            <div className="grid gap-2">
              <Label htmlFor="experiment-description">
                {t('admin.flags.descriptionLabel')}
              </Label>
              <textarea
                id="experiment-description"
                value={experimentForm.data.description}
                onChange={(event) => experimentForm.setData('description', event.target.value)}
                name="description"
                rows={2}
                placeholder={t('admin.flags.descriptionOptional')}
                className={TEXTAREA_CLASS}
              />
            </div>

            <div className="grid gap-4 sm:grid-cols-2">
              <div className="grid gap-2">
                <Label htmlFor="experiment-status">{t('admin.flags.status')}</Label>
                <Select
                  id="experiment-status"
                  value={experimentForm.data.status}
                  onValueChange={(value) => experimentForm.setData('status', value)}
                  name="status"
                  options={statusOptions}
                  ariaLabel={t('admin.flags.status')}
                />
              </div>
              <div className="grid gap-2">
                <Label htmlFor="experiment-traffic">{t('admin.flags.traffic')}</Label>
                <Input
                  id="experiment-traffic"
                  value={experimentForm.data.trafficPercentage}
                  onChange={(event) =>
                    experimentForm.setData('trafficPercentage', event.target.value)
                  }
                  type="number"
                  name="trafficPercentage"
                  min={0}
                  max={100}
                  step={1}
                  inputMode="numeric"
                  placeholder={t('admin.flags.rolloutHint')}
                />
              </div>
            </div>

            <div className="grid gap-2">
              <Label htmlFor="experiment-salt">{t('admin.flags.salt')}</Label>
              <Input
                id="experiment-salt"
                value={experimentForm.data.salt}
                onChange={(event) => experimentForm.setData('salt', event.target.value)}
                type="text"
                name="salt"
                className="font-mono"
                autoComplete="off"
                spellCheck={false}
                placeholder={t('admin.flags.saltOptional')}
              />
            </div>

            <div className="grid gap-3 rounded-lg border border-border p-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="text-sm font-semibold">{t('admin.flags.variants')}</h3>
                <Button variant="outline" size="sm" onClick={addVariant}>
                  <Plus className="size-4" aria-hidden="true" />
                  {t('admin.flags.addVariant')}
                </Button>
              </div>
              {variantDrafts.map((variant, index) => (
                <div
                  key={variant.id}
                  className="grid gap-2 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_6rem_auto] sm:items-center"
                >
                  <Input
                    value={variant.key}
                    onChange={(event) => updateVariant(index, 'key', event.target.value)}
                    type="text"
                    name={`variants.${index}.key`}
                    className="font-mono"
                    autoComplete="off"
                    spellCheck={false}
                    aria-label={`${t('admin.flags.variantKey')} ${index + 1}`}
                    placeholder={t('admin.flags.variantKey')}
                  />
                  <Input
                    value={variant.label}
                    onChange={(event) => updateVariant(index, 'label', event.target.value)}
                    type="text"
                    name={`variants.${index}.label`}
                    autoComplete="off"
                    aria-label={`${t('admin.flags.variantLabel')} ${index + 1}`}
                    placeholder={t('admin.flags.variantLabel')}
                  />
                  <Input
                    value={variant.weight}
                    onChange={(event) => updateVariant(index, 'weight', event.target.value)}
                    type="number"
                    name={`variants.${index}.weight`}
                    min={0}
                    step={1}
                    inputMode="numeric"
                    aria-label={`${t('admin.flags.variantWeight')} ${index + 1}`}
                    placeholder={t('admin.flags.variantWeight')}
                  />
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={variantDrafts.length <= 1}
                    aria-label={`${t('admin.flags.removeVariant')} ${index + 1}`}
                    onClick={() => removeVariant(index)}
                  >
                    <Trash2 className="size-4" aria-hidden="true" />
                  </Button>
                </div>
              ))}
            </div>

            {experimentError ? (
              <p className="text-sm font-medium text-destructive" role="alert">
                {experimentError}
              </p>
            ) : null}
          </form>
        </Dialog>

        {/* Experiment delete dialog */}
        <Dialog
          open={experimentDeleteOpen}
          onOpenChange={setExperimentDeleteOpen}
          title={t('admin.flags.deleteExperiment')}
          description={t('admin.flags.deleteExperiment')}
          footer={
            <>
              <Button variant="outline" onClick={() => setExperimentDeleteOpen(false)}>
                {t('common.cancel')}
              </Button>
              <Button
                variant="destructive"
                disabled={experimentDeleteForm.processing}
                onClick={confirmDeleteExperiment}
              >
                {t('admin.actions.delete')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">
            {t('admin.flags.deleteExperimentConfirm', {
              key: experimentDeleteTarget?.experimentKey ?? '',
            })}
          </p>
          {experimentDeleteError ? (
            <p className="text-sm font-medium text-destructive" role="alert">
              {experimentDeleteError}
            </p>
          ) : null}
        </Dialog>

        {/* Experiment results inspector dialog */}
        <Dialog
          open={resultsOpen}
          onOpenChange={setResultsOpen}
          title={t('admin.flags.resultsTitle')}
          description={t('admin.flags.resultsDescription', { key: resultsKey ?? '' })}
          className="w-[min(52rem,calc(100vw-2rem))]"
          footer={
            <Button variant="outline" onClick={() => setResultsOpen(false)}>
              {t('admin.close')}
            </Button>
          }
        >
          <div className="grid gap-4">
            {resultsLoading ? (
              <div
                className="flex items-center gap-2 text-sm text-muted-foreground"
                role="status"
              >
                <LoaderCircle className="size-4 animate-spin" aria-hidden="true" />
                {t('admin.flags.resultsLoading')}
              </div>
            ) : resultsFailed ? (
              <p className="text-sm font-medium text-destructive" role="alert">
                {t('admin.flags.resultsFailed')}
              </p>
            ) : resultsData ? (
              <>
                <div className="flex flex-wrap items-center gap-2">
                  <Badge variant={experimentStatusVariant(resultsData.status)}>
                    {statusLabel(resultsData.status)}
                  </Badge>
                  <code className="font-mono text-xs text-muted-foreground">
                    {resultsData.experimentKey}
                  </code>
                </div>

                {!hasResultsData ? (
                  <p className="text-sm text-muted-foreground">
                    {t('admin.flags.resultsEmpty')}
                  </p>
                ) : (
                  <>
                    <dl className="grid gap-4 sm:grid-cols-2">
                      <div className="grid gap-1 rounded-lg border border-border p-3">
                        <dt className="text-xs text-muted-foreground">
                          {t('admin.flags.resultsUniqueExposures')}
                        </dt>
                        <dd className="text-lg font-semibold tabular-nums">
                          {formatNumber(resultsData.totalUniqueExposures)}
                        </dd>
                      </div>
                      <div className="grid gap-1 rounded-lg border border-border p-3">
                        <dt className="text-xs text-muted-foreground">
                          {t('admin.flags.resultsTotalExposures')}
                        </dt>
                        <dd className="text-lg font-semibold tabular-nums">
                          {formatNumber(resultsData.totalExposures)}
                        </dd>
                      </div>
                    </dl>

                    {resultsData.variants.map((variant) => (
                      <div
                        key={variant.variantKey}
                        className="grid gap-3 rounded-lg border border-border p-4"
                      >
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <div className="grid gap-0.5">
                            <h3 className="text-sm font-semibold">{variant.label}</h3>
                            <code className="font-mono text-xs text-muted-foreground">
                              {variant.variantKey}
                            </code>
                          </div>
                          <Badge variant="outline">
                            {t('admin.flags.variantWeight')}: {formatNumber(variant.weight)}
                          </Badge>
                        </div>
                        <dl className="flex flex-wrap gap-x-6 gap-y-2 text-sm">
                          <div className="flex items-center gap-2">
                            <dt className="text-muted-foreground">
                              {t('admin.flags.resultsUniqueExposures')}
                            </dt>
                            <dd className="font-medium tabular-nums">
                              {formatNumber(variant.uniqueExposures)}
                            </dd>
                          </div>
                          <div className="flex items-center gap-2">
                            <dt className="text-muted-foreground">
                              {t('admin.flags.resultsTotalExposures')}
                            </dt>
                            <dd className="font-medium tabular-nums">
                              {formatNumber(variant.totalExposures)}
                            </dd>
                          </div>
                        </dl>

                        {variant.outcomes.length === 0 ? (
                          <p className="text-sm text-muted-foreground">
                            {t('admin.flags.resultsNoOutcomes')}
                          </p>
                        ) : (
                          <Table
                            caption={`${variant.label} ${t('admin.flags.resultsOutcomes')}`}
                          >
                            <thead>
                              <tr>
                                <th scope="col">{t('admin.flags.resultsOutcomeKey')}</th>
                                <th scope="col">
                                  <span className="block text-end">
                                    {t('admin.flags.resultsTotalOutcomes')}
                                  </span>
                                </th>
                                <th scope="col">
                                  <span className="block text-end">
                                    {t('admin.flags.resultsConverted')}
                                  </span>
                                </th>
                                <th scope="col">
                                  <span className="block text-end">
                                    {t('admin.flags.resultsConversionRate')}
                                  </span>
                                </th>
                                <th scope="col">
                                  <span className="block text-end">
                                    {t('admin.flags.resultsSum')}
                                  </span>
                                </th>
                                <th scope="col">
                                  <span className="block text-end">
                                    {t('admin.flags.resultsAverage')}
                                  </span>
                                </th>
                              </tr>
                            </thead>
                            <tbody>
                              {variant.outcomes.map((outcome) => (
                                <tr key={outcome.outcomeKey}>
                                  <td>
                                    <code className="font-mono text-xs">
                                      {outcome.outcomeKey}
                                    </code>
                                  </td>
                                  <td className="text-end tabular-nums">
                                    {formatNumber(outcome.totalOutcomes)}
                                  </td>
                                  <td className="text-end tabular-nums">
                                    {formatNumber(outcome.uniqueConvertedSubjects)}
                                  </td>
                                  <td className="text-end tabular-nums">
                                    {formatPercent(outcome.conversionRate)}
                                  </td>
                                  <td className="text-end tabular-nums">
                                    {formatMetric(outcome.sumValue)}
                                  </td>
                                  <td className="text-end tabular-nums">
                                    {formatMetric(outcome.avgValue)}
                                  </td>
                                </tr>
                              ))}
                            </tbody>
                          </Table>
                        )}
                      </div>
                    ))}
                  </>
                )}
              </>
            ) : null}
          </div>
        </Dialog>
      </div>
    </AppLayout>
  );
}

<script setup lang="ts">
import { computed, ref } from 'vue';
import { Head } from '@inertiajs/vue3';
import {
  CheckCircle2,
  Download,
  FileDown,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  TriangleAlert,
} from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import AlertTitle from '@/components/ui/AlertTitle.vue';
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
import Table from '@/components/ui/Table.vue';
import SettingsLayout from '@/layouts/SettingsLayout.vue';
import { useI18n } from '@/composables/useI18n';
import { csrfHeaders, extractErrorMessage } from '@/lib/webauthn';
import type { SelectOption } from '@/components/ui';
import type {
  PrivacyConsentDto,
  PrivacyConsentStatusDto,
  PrivacyDeletionModeDto,
  PrivacyDeletionRequestDto,
  PrivacyDeletionScopeDto,
  PrivacyDeletionStatusDto,
  PrivacyExportRequestDto,
  PrivacyExportStatusDto,
  PrivacySettingsPageProps,
} from '@/types/privacy';

interface SoleOwnerBlockPayload {
  accountId: string;
  accountName: string | null;
  memberCount: number;
  reason: string;
}

type BadgeVariant = 'default' | 'secondary' | 'destructive' | 'outline' | 'success' | 'warning' | 'info';

const props = defineProps<PrivacySettingsPageProps>();
const { t, formatDate, formatNumber } = useI18n();

const exportsList = ref<PrivacyExportRequestDto[]>([...props.exports]);
const consentsList = ref<PrivacyConsentDto[]>([...props.consents]);
const deletionsList = ref<PrivacyDeletionRequestDto[]>([...props.deletions]);

const exportScope = ref<'account' | 'global'>('account');
const requestingExport = ref(false);
const downloadingExportId = ref<string | null>(null);

const consentPurpose = ref('');
const consentPolicyVersion = ref('1.0');
const consentSource = ref('privacy_settings');
const savingConsent = ref(false);
const withdrawingPurpose = ref<string | null>(null);

const deletionMode = ref<PrivacyDeletionModeDto>('delete');
const deletionScope = ref<PrivacyDeletionScopeDto>('account');
const deletionReason = ref('');
const deletionDialogOpen = ref(false);
const requestingDeletion = ref(false);
const soleOwnerBlocks = ref<SoleOwnerBlockPayload[]>([]);

const errorMessage = ref<string | null>(null);
const statusMessage = ref<string | null>(null);

const scopeOptions = computed<SelectOption[]>(() => [
  { value: 'account', label: t('privacy.scope.account') },
  { value: 'global', label: t('privacy.scope.global') },
]);

const deletionModeOptions = computed<SelectOption[]>(() => [
  { value: 'delete', label: t('privacy.deletion.mode.delete') },
  { value: 'anonymize', label: t('privacy.deletion.mode.anonymize') },
]);

function exportStatusVariant(status: PrivacyExportStatusDto): BadgeVariant {
  switch (status) {
    case 'completed':
      return 'success';
    case 'failed':
      return 'destructive';
    case 'expired':
      return 'outline';
    case 'processing':
      return 'info';
    default:
      return 'warning';
  }
}

function deletionStatusVariant(status: PrivacyDeletionStatusDto): BadgeVariant {
  switch (status) {
    case 'completed':
      return 'success';
    case 'retained':
      return 'warning';
    case 'blocked_sole_owner':
    case 'failed':
      return 'destructive';
    case 'processing':
      return 'info';
    default:
      return 'outline';
  }
}

function formatBytes(bytes: number | null): string {
  if (bytes === null || !Number.isFinite(bytes)) {
    return '—';
  }
  if (bytes < 1024) {
    return `${formatNumber(bytes)} B`;
  }
  const units = ['KB', 'MB', 'GB'];
  let value = bytes / 1024;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return `${formatNumber(value, { maximumFractionDigits: 1 })} ${units[index]}`;
}

function exportStatusLabel(status: PrivacyExportStatusDto): string {
  switch (status) {
    case 'pending':
      return t('privacy.exports.status.pending');
    case 'processing':
      return t('privacy.exports.status.processing');
    case 'completed':
      return t('privacy.exports.status.completed');
    case 'failed':
      return t('privacy.exports.status.failed');
    case 'expired':
      return t('privacy.exports.status.expired');
  }
}

function consentStatusLabel(status: PrivacyConsentStatusDto): string {
  switch (status) {
    case 'granted':
      return t('privacy.consents.status.granted');
    case 'withdrawn':
      return t('privacy.consents.status.withdrawn');
  }
}

function deletionModeLabel(mode: PrivacyDeletionModeDto): string {
  switch (mode) {
    case 'delete':
      return t('privacy.deletion.mode.delete');
    case 'anonymize':
      return t('privacy.deletion.mode.anonymize');
  }
}

function deletionStatusLabel(status: PrivacyDeletionStatusDto): string {
  switch (status) {
    case 'pending':
      return t('privacy.deletion.status.pending');
    case 'processing':
      return t('privacy.deletion.status.processing');
    case 'completed':
      return t('privacy.deletion.status.completed');
    case 'retained':
      return t('privacy.deletion.status.retained');
    case 'blocked_sole_owner':
      return t('privacy.deletion.status.blocked_sole_owner');
    case 'failed':
      return t('privacy.deletion.status.failed');
  }
}

function isSafeUrl(raw: string): boolean {
  const trimmed = raw.trim();
  if (trimmed === '' || trimmed.includes('\\') || trimmed.startsWith('//')) {
    return false;
  }
  try {
    const origin = typeof window !== 'undefined' ? window.location.origin : 'http://localhost';
    const parsed = new URL(trimmed, origin);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      return false;
    }
    if (trimmed.startsWith('/')) {
      return parsed.origin === origin;
    }
    return true;
  } catch {
    return false;
  }
}

function setExportScope(value: string | undefined): void {
  if (value === 'account' || value === 'global') {
    exportScope.value = value;
  }
}

function setDeletionMode(value: string | undefined): void {
  if (value === 'delete' || value === 'anonymize') {
    deletionMode.value = value;
  }
}

function setDeletionScope(value: string | undefined): void {
  if (value === 'account' || value === 'global') {
    deletionScope.value = value;
  }
}

function upsertExport(item: PrivacyExportRequestDto): void {
  exportsList.value = [item, ...exportsList.value.filter((row) => row.id !== item.id)];
}

function upsertConsent(item: PrivacyConsentDto): void {
  consentsList.value = [item, ...consentsList.value.filter((row) => row.id !== item.id)];
}

function upsertDeletion(item: PrivacyDeletionRequestDto): void {
  deletionsList.value = [item, ...deletionsList.value.filter((row) => row.id !== item.id)];
}

async function requestExport(): Promise<void> {
  requestingExport.value = true;
  errorMessage.value = null;
  statusMessage.value = null;
  try {
    const response = await fetch('/settings/privacy/exports', {
      method: 'POST',
      headers: csrfHeaders(),
      credentials: 'same-origin',
      body: JSON.stringify({ scope: exportScope.value }),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      errorMessage.value = extractErrorMessage(payload, t('privacy.errors.export'));
      return;
    }
    const data = payload as { export?: PrivacyExportRequestDto; downloadUrl?: string | null } | null;
    if (data?.export) {
      upsertExport(data.export);
    }
    if (data?.downloadUrl && isSafeUrl(data.downloadUrl)) {
      window.open(data.downloadUrl, '_blank', 'noopener,noreferrer');
    }
    statusMessage.value = t('privacy.exports.requested');
  } catch {
    errorMessage.value = t('privacy.errors.export');
  } finally {
    requestingExport.value = false;
  }
}

async function mintExportDownload(exportRow: PrivacyExportRequestDto): Promise<void> {
  downloadingExportId.value = exportRow.id;
  errorMessage.value = null;
  try {
    const response = await fetch(
      `/settings/privacy/exports/${encodeURIComponent(exportRow.id)}/download-url`,
      {
        method: 'POST',
        headers: csrfHeaders(),
        credentials: 'same-origin',
      },
    );
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      errorMessage.value = extractErrorMessage(payload, t('privacy.errors.downloadExport'));
      return;
    }
    const data = payload as { export?: PrivacyExportRequestDto; downloadUrl?: string | null } | null;
    if (data?.export) {
      upsertExport(data.export);
    }
    if (data?.downloadUrl && isSafeUrl(data.downloadUrl)) {
      window.open(data.downloadUrl, '_blank', 'noopener,noreferrer');
    } else {
      errorMessage.value = t('privacy.errors.downloadExport');
    }
  } catch {
    errorMessage.value = t('privacy.errors.downloadExport');
  } finally {
    downloadingExportId.value = null;
  }
}

async function grantConsent(): Promise<void> {
  const purpose = consentPurpose.value.trim();
  const policyVersion = consentPolicyVersion.value.trim();
  errorMessage.value = null;
  statusMessage.value = null;
  if (purpose === '' || policyVersion === '') {
    errorMessage.value = t('privacy.errors.consentFields');
    return;
  }
  savingConsent.value = true;
  try {
    const response = await fetch('/settings/privacy/consents', {
      method: 'POST',
      headers: csrfHeaders(),
      credentials: 'same-origin',
      body: JSON.stringify({
        purpose,
        policyVersion,
        source: consentSource.value.trim() || 'privacy_settings',
      }),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      errorMessage.value = extractErrorMessage(payload, t('privacy.errors.consentSave'));
      return;
    }
    const data = payload as { consent?: PrivacyConsentDto } | null;
    if (data?.consent) {
      upsertConsent(data.consent);
    }
    consentPurpose.value = '';
    statusMessage.value = t('privacy.consents.granted');
  } catch {
    errorMessage.value = t('privacy.errors.consentSave');
  } finally {
    savingConsent.value = false;
  }
}

async function withdrawConsent(purpose: string): Promise<void> {
  withdrawingPurpose.value = purpose;
  errorMessage.value = null;
  statusMessage.value = null;
  try {
    const response = await fetch('/settings/privacy/consents/withdraw', {
      method: 'POST',
      headers: csrfHeaders(),
      credentials: 'same-origin',
      body: JSON.stringify({ purpose }),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      errorMessage.value = extractErrorMessage(payload, t('privacy.errors.consentWithdraw'));
      return;
    }
    const data = payload as { consent?: PrivacyConsentDto } | null;
    if (data?.consent) {
      upsertConsent(data.consent);
    }
    statusMessage.value = t('privacy.consents.withdrawn');
  } catch {
    errorMessage.value = t('privacy.errors.consentWithdraw');
  } finally {
    withdrawingPurpose.value = null;
  }
}

async function submitDeletion(): Promise<void> {
  requestingDeletion.value = true;
  errorMessage.value = null;
  statusMessage.value = null;
  soleOwnerBlocks.value = [];
  try {
    const response = await fetch('/settings/privacy/deletions', {
      method: 'POST',
      headers: csrfHeaders(),
      credentials: 'same-origin',
      body: JSON.stringify({
        mode: deletionMode.value,
        scope: deletionScope.value,
        reason: deletionReason.value.trim() || null,
      }),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (response.status === 409) {
      const conflict = payload as { error?: string; blocks?: SoleOwnerBlockPayload[] } | null;
      soleOwnerBlocks.value = Array.isArray(conflict?.blocks) ? conflict.blocks : [];
      errorMessage.value =
        soleOwnerBlocks.value.length > 0 ? null : t('privacy.deletion.blockedTitle');
      deletionDialogOpen.value = false;
      return;
    }
    if (!response.ok) {
      errorMessage.value = extractErrorMessage(payload, t('privacy.errors.deletion'));
      deletionDialogOpen.value = false;
      return;
    }
    const data = payload as { deletion?: PrivacyDeletionRequestDto } | null;
    if (data?.deletion) {
      upsertDeletion(data.deletion);
    }
    deletionReason.value = '';
    deletionDialogOpen.value = false;
    statusMessage.value = t('privacy.deletion.requested');
  } catch {
    errorMessage.value = t('privacy.errors.deletion');
    deletionDialogOpen.value = false;
  } finally {
    requestingDeletion.value = false;
  }
}
</script>

<template>
  <SettingsLayout>
    <Head :title="t('privacy.title')" />

    <div class="flex flex-col gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{{ t('privacy.title') }}</h1>
        <p class="text-sm text-muted-foreground">{{ t('privacy.description') }}</p>
      </header>

      <Alert v-if="errorMessage" variant="destructive" role="alert">
        <TriangleAlert class="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
        <AlertDescription>{{ errorMessage }}</AlertDescription>
      </Alert>

      <Alert v-if="statusMessage" variant="success" role="status">
        <CheckCircle2 class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
        <AlertDescription>{{ statusMessage }}</AlertDescription>
      </Alert>

      <Alert v-if="soleOwnerBlocks.length > 0" variant="destructive" role="alert">
        <ShieldAlert class="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
        <div class="grid gap-2">
          <AlertTitle>{{ t('privacy.deletion.blockedTitle') }}</AlertTitle>
          <AlertDescription>
            <p class="mb-2">{{ t('privacy.deletion.blockedDescription') }}</p>
            <ul class="grid gap-1.5 text-sm">
              <li
                v-for="block in soleOwnerBlocks"
                :key="block.accountId"
                class="rounded-md border border-destructive/30 bg-background/60 px-3 py-2"
              >
                <p class="font-medium text-foreground">
                  {{ block.accountName || block.accountId }}
                  <span class="ms-2 text-xs text-muted-foreground tabular-nums">
                    {{ t('privacy.deletion.blockMembers', { count: block.memberCount }) }}
                  </span>
                </p>
                <p class="text-xs text-muted-foreground">{{ block.reason }}</p>
              </li>
            </ul>
          </AlertDescription>
        </div>
      </Alert>

      <!-- Data Exports -->
      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('privacy.exports.title') }}</CardTitle>
          <CardDescription>{{ t('privacy.exports.description') }}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-5">
          <form class="flex flex-col gap-3 sm:flex-row sm:items-end" @submit.prevent="requestExport">
            <div class="grid gap-1.5 sm:w-56">
              <Label for="privacy-export-scope">{{ t('privacy.scope.label') }}</Label>
              <Select
                id="privacy-export-scope"
                :model-value="exportScope"
                :options="scopeOptions"
                :disabled="requestingExport"
                @update:model-value="setExportScope"
              />
            </div>
            <Button type="submit" :disabled="requestingExport">
              <FileDown class="size-4 shrink-0" aria-hidden="true" />
              {{
                requestingExport
                  ? t('privacy.exports.requesting')
                  : t('privacy.exports.requestAction')
              }}
            </Button>
          </form>

          <p v-if="exportsList.length === 0" class="text-sm text-muted-foreground">
            {{ t('privacy.exports.empty') }}
          </p>

          <Table v-else :caption="t('privacy.exports.title')">
            <thead>
              <tr>
                <th scope="col">{{ t('privacy.exports.columns.scope') }}</th>
                <th scope="col">{{ t('privacy.exports.columns.status') }}</th>
                <th scope="col"><span class="block text-end">{{ t('privacy.exports.columns.size') }}</span></th>
                <th scope="col"><span class="block text-end">{{ t('privacy.exports.columns.redacted') }}</span></th>
                <th scope="col">{{ t('privacy.exports.columns.created') }}</th>
                <th scope="col"><span class="block text-end">{{ t('common.actions') }}</span></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="row in exportsList" :key="row.id">
                <td class="capitalize">{{ row.scope }}</td>
                <td>
                  <Badge :variant="exportStatusVariant(row.status)">
                    {{ exportStatusLabel(row.status) }}
                  </Badge>
                </td>
                <td class="whitespace-nowrap tabular-nums">
                  <span class="block text-end">{{ formatBytes(row.sizeBytes) }}</span>
                </td>
                <td class="whitespace-nowrap tabular-nums">
                  <span class="block text-end">{{ formatNumber(row.redactedFieldCount) }}</span>
                </td>
                <td class="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                  {{ formatDate(row.createdAt) || '—' }}
                </td>
                <td>
                  <div class="flex justify-end">
                    <Button
                      v-if="row.status === 'completed' && row.storageObjectKey"
                      variant="outline"
                      size="sm"
                      :disabled="downloadingExportId === row.id"
                      @click="mintExportDownload(row)"
                    >
                      <Download class="size-4 shrink-0" aria-hidden="true" />
                      {{ t('privacy.exports.downloadAction') }}
                    </Button>
                    <span v-else class="text-xs text-muted-foreground">—</span>
                  </div>
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>

      <!-- Consents -->
      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('privacy.consents.title') }}</CardTitle>
          <CardDescription>{{ t('privacy.consents.description') }}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-5">
          <form class="grid gap-4 sm:grid-cols-12" novalidate @submit.prevent="grantConsent">
            <div class="grid gap-1.5 sm:col-span-5">
              <Label for="consent-purpose">{{ t('privacy.consents.purposeLabel') }}</Label>
              <Input
                id="consent-purpose"
                v-model="consentPurpose"
                :placeholder="t('privacy.consents.purposePlaceholder')"
                :disabled="savingConsent"
                required
              />
            </div>
            <div class="grid gap-1.5 sm:col-span-3">
              <Label for="consent-version">{{ t('privacy.consents.versionLabel') }}</Label>
              <Input
                id="consent-version"
                v-model="consentPolicyVersion"
                class="font-mono text-sm"
                :disabled="savingConsent"
                required
              />
            </div>
            <div class="flex items-end sm:col-span-4">
              <Button
                type="submit"
                class="w-full"
                :disabled="
                  savingConsent ||
                  consentPurpose.trim() === '' ||
                  consentPolicyVersion.trim() === ''
                "
              >
                <ShieldCheck class="size-4 shrink-0" aria-hidden="true" />
                {{ t('privacy.consents.grantAction') }}
              </Button>
            </div>
          </form>

          <p v-if="consentsList.length === 0" class="text-sm text-muted-foreground">
            {{ t('privacy.consents.empty') }}
          </p>

          <Table v-else :caption="t('privacy.consents.title')">
            <thead>
              <tr>
                <th scope="col">{{ t('privacy.consents.columns.purpose') }}</th>
                <th scope="col">{{ t('privacy.consents.columns.version') }}</th>
                <th scope="col">{{ t('privacy.consents.columns.status') }}</th>
                <th scope="col">{{ t('privacy.consents.columns.grantedAt') }}</th>
                <th scope="col"><span class="block text-end">{{ t('common.actions') }}</span></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="consent in consentsList" :key="consent.id">
                <td class="font-mono text-xs font-medium">{{ consent.purpose }}</td>
                <td class="font-mono text-xs tabular-nums">{{ consent.policyVersion }}</td>
                <td>
                  <Badge :variant="consent.status === 'granted' ? 'success' : 'outline'">
                    {{ consentStatusLabel(consent.status) }}
                  </Badge>
                </td>
                <td class="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                  {{ formatDate(consent.grantedAt) || '—' }}
                </td>
                <td>
                  <div class="flex justify-end">
                    <Button
                      v-if="consent.status === 'granted'"
                      variant="outline"
                      size="sm"
                      :disabled="withdrawingPurpose === consent.purpose"
                      @click="withdrawConsent(consent.purpose)"
                    >
                      {{ t('privacy.consents.withdrawAction') }}
                    </Button>
                    <span v-else class="text-xs text-muted-foreground tabular-nums">
                      {{ formatDate(consent.withdrawnAt) || '—' }}
                    </span>
                  </div>
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>

      <!-- Account Deletion / Anonymization -->
      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('privacy.deletion.title') }}</CardTitle>
          <CardDescription>{{ t('privacy.deletion.description') }}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-5">
          <Alert v-if="!props.allowSelfDeletion" variant="default" role="note">
            <AlertDescription class="text-muted-foreground">
              {{ t('privacy.deletion.disabledNote') }}
            </AlertDescription>
          </Alert>

          <form
            v-else
            class="grid gap-4"
            novalidate
            @submit.prevent="deletionDialogOpen = true"
          >
            <div class="grid gap-4 sm:grid-cols-2">
              <div class="grid gap-1.5">
                <Label for="deletion-mode">{{ t('privacy.deletion.modeLabel') }}</Label>
                <Select
                  id="deletion-mode"
                  :model-value="deletionMode"
                  :options="deletionModeOptions"
                  @update:model-value="setDeletionMode"
                />
              </div>
              <div class="grid gap-1.5">
                <Label for="deletion-scope">{{ t('privacy.scope.label') }}</Label>
                <Select
                  id="deletion-scope"
                  :model-value="deletionScope"
                  :options="scopeOptions"
                  @update:model-value="setDeletionScope"
                />
              </div>
            </div>

            <div class="grid gap-1.5">
              <Label for="deletion-reason">{{ t('privacy.deletion.reasonLabel') }}</Label>
              <Input
                id="deletion-reason"
                v-model="deletionReason"
                :placeholder="t('privacy.deletion.reasonPlaceholder')"
              />
            </div>

            <div class="flex justify-start">
              <Button type="submit" variant="destructive">
                <Trash2 class="size-4 shrink-0" aria-hidden="true" />
                {{ t('privacy.deletion.requestAction') }}
              </Button>
            </div>
          </form>

          <div v-if="deletionsList.length > 0" class="grid gap-2 pt-2">
            <h3 class="text-sm font-semibold text-foreground">
              {{ t('privacy.deletion.historyTitle') }}
            </h3>
            <Table :caption="t('privacy.deletion.historyTitle')">
              <thead>
                <tr>
                  <th scope="col">{{ t('privacy.deletion.columns.mode') }}</th>
                  <th scope="col">{{ t('privacy.deletion.columns.scope') }}</th>
                  <th scope="col">{{ t('privacy.deletion.columns.status') }}</th>
                  <th scope="col">{{ t('privacy.deletion.columns.created') }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="item in deletionsList" :key="item.id">
                  <td>{{ deletionModeLabel(item.mode) }}</td>
                  <td class="capitalize">{{ item.scope }}</td>
                  <td>
                    <Badge :variant="deletionStatusVariant(item.status)">
                      {{ deletionStatusLabel(item.status) }}
                    </Badge>
                  </td>
                  <td class="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                    {{ formatDate(item.createdAt) || '—' }}
                  </td>
                </tr>
              </tbody>
            </Table>
          </div>
        </CardContent>
      </Card>

      <Dialog
        v-model:open="deletionDialogOpen"
        :title="t('privacy.deletion.dialogTitle')"
        :description="
          t('privacy.deletion.dialogDescription', {
            mode:
              deletionMode === 'delete'
                ? t('privacy.deletion.mode.delete')
                : t('privacy.deletion.mode.anonymize'),
            scope:
              deletionScope === 'account'
                ? t('privacy.scope.account')
                : t('privacy.scope.global'),
          })
        "
        :close-label="t('app.close')"
      >
        <p class="text-sm text-muted-foreground">{{ t('privacy.deletion.dialogWarning') }}</p>
        <template #footer>
          <Button
            variant="outline"
            :disabled="requestingDeletion"
            @click="deletionDialogOpen = false"
          >
            {{ t('common.cancel') }}
          </Button>
          <Button
            variant="destructive"
            :disabled="requestingDeletion"
            @click="submitDeletion"
          >
            {{ t('privacy.deletion.confirmAction') }}
          </Button>
        </template>
      </Dialog>
    </div>
  </SettingsLayout>
</template>

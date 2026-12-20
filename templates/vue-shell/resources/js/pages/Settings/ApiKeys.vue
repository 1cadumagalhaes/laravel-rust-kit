<script setup lang="ts">
import { computed, ref } from 'vue';
import { Head, router } from '@inertiajs/vue3';
import {
  Check,
  Copy,
  KeyRound,
  Plus,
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
  ApiKeyDto,
  ApiKeyEnvironment,
  ApiKeysPageProps,
  CreatedApiKeyResponseDto,
} from '@/types/api';

const props = defineProps<ApiKeysPageProps>();
const { t, formatDate, formatNumber } = useI18n();

const keys = ref<ApiKeyDto[]>([...props.keys]);
const createDialogOpen = ref(false);
const revokeDialogOpen = ref(false);
const keyToRevoke = ref<ApiKeyDto | null>(null);

const name = ref('');
const environment = ref<ApiKeyEnvironment>(props.defaultEnvironment);
const selectedScopes = ref<string[]>([]);
const rateLimitInput = ref(String(props.defaultRateLimitPerMinute));
const expiresAtInput = ref('');

const creating = ref(false);
const revoking = ref(false);
const revealedSecret = ref<string | null>(null);
const revealedName = ref<string>('');
const copied = ref(false);
const errorMessage = ref<string | null>(null);

const environmentOptions = computed<SelectOption[]>(() =>
  props.environments.map((env) => ({
    value: env,
    label: env === 'live' ? t('apiKeys.env.live') : t('apiKeys.env.test'),
  })),
);

function setEnvironment(value: string | undefined): void {
  if (value === 'live' || value === 'test') {
    environment.value = value;
  }
}

function toggleScope(scope: string): void {
  if (selectedScopes.value.includes(scope)) {
    selectedScopes.value = selectedScopes.value.filter((item) => item !== scope);
  } else {
    selectedScopes.value = [...selectedScopes.value, scope];
  }
}

function openCreateDialog(): void {
  errorMessage.value = null;
  name.value = '';
  environment.value = props.defaultEnvironment;
  selectedScopes.value = props.availableScopes.slice(0, 1).map((opt) => opt.scope);
  rateLimitInput.value = String(props.defaultRateLimitPerMinute);
  expiresAtInput.value = '';
  createDialogOpen.value = true;
}

function keyStatus(item: ApiKeyDto): 'revoked' | 'expired' | 'active' {
  if (item.revokedAt !== null) {
    return 'revoked';
  }
  if (item.expiresAt !== null) {
    const expiry = new Date(item.expiresAt);
    if (!Number.isNaN(expiry.getTime()) && expiry.getTime() <= Date.now()) {
      return 'expired';
    }
  }
  return 'active';
}

async function createKey(): Promise<void> {
  errorMessage.value = null;
  const trimmedName = name.value.trim();
  if (trimmedName === '') {
    errorMessage.value = t('apiKeys.errors.nameRequired');
    return;
  }
  if (selectedScopes.value.length === 0) {
    errorMessage.value = t('apiKeys.errors.scopesRequired');
    return;
  }

  let rateLimitPerMinute: number | null = null;
  const rawLimit = rateLimitInput.value.trim();
  if (rawLimit !== '') {
    const parsed = Number(rawLimit);
    if (!Number.isInteger(parsed) || parsed < 1 || parsed > props.maxRateLimitPerMinute) {
      errorMessage.value = t('apiKeys.errors.rateLimitRange', {
        max: formatNumber(props.maxRateLimitPerMinute),
      });
      return;
    }
    rateLimitPerMinute = parsed;
  }

  let expiresAt: string | null = null;
  if (expiresAtInput.value.trim() !== '') {
    const parsedDate = new Date(expiresAtInput.value);
    if (Number.isNaN(parsedDate.getTime()) || parsedDate.getTime() <= Date.now()) {
      errorMessage.value = t('apiKeys.errors.invalidExpiry');
      return;
    }
    expiresAt = parsedDate.toISOString();
  }

  creating.value = true;
  try {
    const response = await fetch('/settings/api-keys', {
      method: 'POST',
      headers: csrfHeaders(),
      credentials: 'same-origin',
      body: JSON.stringify({
        name: trimmedName,
        environment: environment.value,
        scopes: selectedScopes.value,
        rateLimitPerMinute,
        expiresAt,
      }),
    });
    const payload: unknown = await response.json().catch(() => null);
    if (!response.ok) {
      errorMessage.value = extractErrorMessage(payload, t('apiKeys.errors.create'));
      return;
    }
    const created = payload as Partial<CreatedApiKeyResponseDto> | null;
    if (created?.apiKey) {
      keys.value = [created.apiKey, ...keys.value];
      revealedName.value = created.apiKey.name;
    }
    if (created?.plaintextKey) {
      revealedSecret.value = created.plaintextKey;
      copied.value = false;
    }
    createDialogOpen.value = false;
  } catch {
    errorMessage.value = t('apiKeys.errors.create');
  } finally {
    creating.value = false;
  }
}

async function copySecret(): Promise<void> {
  if (!revealedSecret.value || typeof navigator === 'undefined' || !navigator.clipboard) {
    return;
  }
  try {
    await navigator.clipboard.writeText(revealedSecret.value);
    copied.value = true;
  } catch {
    copied.value = false;
  }
}

function dismissSecret(): void {
  revealedSecret.value = null;
  revealedName.value = '';
  copied.value = false;
}

function requestRevoke(item: ApiKeyDto): void {
  keyToRevoke.value = item;
  revokeDialogOpen.value = true;
}

function confirmRevoke(): void {
  const target = keyToRevoke.value;
  if (!target || !props.canManage) {
    return;
  }
  errorMessage.value = null;
  revoking.value = true;
  router.delete(`/settings/api-keys/${encodeURIComponent(target.id)}`, {
    preserveScroll: true,
    onSuccess: () => {
      keys.value = keys.value.map((item) =>
        item.id === target.id
          ? { ...item, revokedAt: new Date().toISOString() }
          : item,
      );
      revokeDialogOpen.value = false;
      keyToRevoke.value = null;
    },
    onError: () => {
      errorMessage.value = t('apiKeys.errors.revoke');
    },
    onFinish: () => {
      revoking.value = false;
    },
  });
}
</script>

<template>
  <SettingsLayout>
    <Head :title="t('apiKeys.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">{{ t('apiKeys.title') }}</h1>
          <p class="text-sm text-muted-foreground">{{ t('apiKeys.description') }}</p>
        </div>

        <Button v-if="props.canManage" @click="openCreateDialog">
          <Plus class="size-4 shrink-0" aria-hidden="true" />
          {{ t('apiKeys.actions.create') }}
        </Button>
      </header>

      <Alert v-if="revealedSecret" variant="warning" role="alert">
        <TriangleAlert class="mt-0.5 size-5 shrink-0 text-warning" aria-hidden="true" />
        <div class="grid min-w-0 flex-1 gap-2">
          <AlertTitle>{{ t('apiKeys.reveal.title', { name: revealedName }) }}</AlertTitle>
          <AlertDescription class="grid gap-3">
            <p>{{ t('apiKeys.reveal.warning') }}</p>
            <div class="flex flex-col gap-2 sm:flex-row sm:items-center">
              <code
                class="block min-w-0 flex-1 overflow-x-auto rounded-md border border-border bg-background px-3 py-2 font-mono text-xs text-foreground select-all"
              >
                {{ revealedSecret }}
              </code>
              <div class="flex shrink-0 items-center gap-2">
                <Button variant="outline" size="sm" @click="copySecret">
                  <Check v-if="copied" class="size-4 shrink-0 text-success" aria-hidden="true" />
                  <Copy v-else class="size-4 shrink-0" aria-hidden="true" />
                  {{ copied ? t('apiKeys.reveal.copied') : t('apiKeys.reveal.copy') }}
                </Button>
                <Button variant="ghost" size="sm" @click="dismissSecret">
                  {{ t('app.dismiss') }}
                </Button>
              </div>
            </div>
          </AlertDescription>
        </div>
      </Alert>

      <Alert v-if="errorMessage" variant="destructive" role="alert">
        <AlertDescription>{{ errorMessage }}</AlertDescription>
      </Alert>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('apiKeys.list.title') }}</CardTitle>
          <CardDescription class="tabular-nums">
            {{
              t('apiKeys.list.description', {
                max: formatNumber(props.maxRateLimitPerMinute),
              })
            }}
          </CardDescription>
        </CardHeader>
        <CardContent>
          <div
            v-if="keys.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center"
          >
            <KeyRound class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">{{ t('apiKeys.empty.title') }}</p>
            <p class="text-sm text-muted-foreground">{{ t('apiKeys.empty.description') }}</p>
          </div>

          <Table v-else :caption="t('apiKeys.list.title')">
            <thead>
              <tr>
                <th scope="col">{{ t('apiKeys.columns.name') }}</th>
                <th scope="col">{{ t('apiKeys.columns.prefix') }}</th>
                <th scope="col">{{ t('apiKeys.columns.scopes') }}</th>
                <th scope="col"><span class="block text-end">{{ t('apiKeys.columns.rateLimit') }}</span></th>
                <th scope="col">{{ t('apiKeys.columns.lastUsed') }}</th>
                <th scope="col">{{ t('apiKeys.columns.status') }}</th>
                <th scope="col"><span class="block text-end">{{ t('common.actions') }}</span></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="item in keys" :key="item.id">
                <td>
                  <div class="grid gap-0.5">
                    <span class="font-medium text-foreground">{{ item.name }}</span>
                    <span class="text-xs uppercase text-muted-foreground">{{ item.environment }}</span>
                  </div>
                </td>
                <td class="whitespace-nowrap font-mono text-xs tabular-nums">
                  {{ item.keyPrefix }}…
                </td>
                <td class="font-mono text-xs text-muted-foreground">
                  {{ item.scopes.join(', ') }}
                </td>
                <td class="whitespace-nowrap tabular-nums">
                  <span class="block text-end">
                    {{
                      item.rateLimitPerMinute !== null
                        ? `${formatNumber(item.rateLimitPerMinute)}/min`
                        : '—'
                    }}
                  </span>
                </td>
                <td class="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
                  {{ formatDate(item.lastUsedAt) || '—' }}
                </td>
                <td>
                  <Badge
                    :variant="
                      keyStatus(item) === 'active'
                        ? 'success'
                        : keyStatus(item) === 'expired'
                          ? 'warning'
                          : 'outline'
                    "
                  >
                    {{
                      keyStatus(item) === 'active'
                        ? t('apiKeys.status.active')
                        : keyStatus(item) === 'expired'
                          ? t('apiKeys.status.expired')
                          : t('apiKeys.status.revoked')
                    }}
                  </Badge>
                </td>
                <td>
                  <div v-if="props.canManage && item.revokedAt === null" class="flex justify-end">
                    <Button variant="destructive" size="sm" @click="requestRevoke(item)">
                      <Trash2 class="size-4 shrink-0" aria-hidden="true" />
                      {{ t('apiKeys.actions.revoke') }}
                    </Button>
                  </div>
                  <span v-else class="block text-end text-xs text-muted-foreground">—</span>
                </td>
              </tr>
            </tbody>
          </Table>
        </CardContent>
      </Card>

      <Dialog
        v-model:open="createDialogOpen"
        :title="t('apiKeys.create.title')"
        :description="t('apiKeys.create.description')"
        :close-label="t('app.close')"
      >
        <form class="grid gap-4" novalidate @submit.prevent="createKey">
          <div class="grid gap-1.5">
            <Label for="api-key-name">{{ t('apiKeys.fields.name') }}</Label>
            <Input
              id="api-key-name"
              v-model="name"
              :placeholder="t('apiKeys.fields.namePlaceholder')"
              :disabled="creating"
              required
            />
          </div>

          <div class="grid gap-4 sm:grid-cols-2">
            <div class="grid gap-1.5">
              <Label for="api-key-env">{{ t('apiKeys.fields.environment') }}</Label>
              <Select
                id="api-key-env"
                :model-value="environment"
                :options="environmentOptions"
                :disabled="creating"
                @update:model-value="setEnvironment"
              />
            </div>

            <div class="grid gap-1.5">
              <Label for="api-key-rate-limit">{{ t('apiKeys.fields.rateLimit') }}</Label>
              <Input
                id="api-key-rate-limit"
                v-model="rateLimitInput"
                type="number"
                min="1"
                :max="props.maxRateLimitPerMinute"
                class="tabular-nums"
                :disabled="creating"
              />
            </div>
          </div>

          <div class="grid gap-1.5">
            <Label for="api-key-expires">{{ t('apiKeys.fields.expiresAt') }}</Label>
            <Input
              id="api-key-expires"
              v-model="expiresAtInput"
              type="datetime-local"
              :disabled="creating"
            />
          </div>

          <fieldset class="grid gap-2">
            <legend class="text-sm font-medium text-foreground">
              {{ t('apiKeys.fields.scopes') }}
            </legend>
            <p v-if="props.availableScopes.length === 0" class="text-xs text-muted-foreground">
              {{ t('apiKeys.fields.noScopes') }}
            </p>
            <div
              v-else
              class="grid max-h-48 gap-1.5 overflow-y-auto rounded-lg border border-border p-3"
            >
              <label
                v-for="option in props.availableScopes"
                :key="option.scope"
                class="flex cursor-pointer items-center gap-2.5 text-sm"
              >
                <input
                  type="checkbox"
                  :checked="selectedScopes.includes(option.scope)"
                  :disabled="creating"
                  class="size-4 accent-primary"
                  @change="toggleScope(option.scope)"
                />
                <span class="min-w-0 truncate">
                  <span class="font-medium text-foreground">{{ option.label }}</span>
                  <span class="ms-1.5 font-mono text-xs text-muted-foreground">
                    {{ option.scope }}
                  </span>
                </span>
              </label>
            </div>
          </fieldset>

          <div class="flex flex-wrap justify-end gap-2 pt-2">
            <Button variant="outline" :disabled="creating" @click="createDialogOpen = false">
              {{ t('common.cancel') }}
            </Button>
            <Button type="submit" :disabled="creating || name.trim() === '' || selectedScopes.length === 0">
              {{ creating ? t('apiKeys.actions.creating') : t('apiKeys.actions.create') }}
            </Button>
          </div>
        </form>
      </Dialog>

      <Dialog
        v-model:open="revokeDialogOpen"
        :title="t('apiKeys.revoke.title')"
        :description="
          keyToRevoke
            ? t('apiKeys.revoke.description', { name: keyToRevoke.name })
            : ''
        "
        :close-label="t('app.close')"
      >
        <p class="text-sm text-muted-foreground">{{ t('apiKeys.revoke.warning') }}</p>
        <template #footer>
          <Button variant="outline" :disabled="revoking" @click="revokeDialogOpen = false">
            {{ t('common.cancel') }}
          </Button>
          <Button variant="destructive" :disabled="revoking" @click="confirmRevoke">
            {{ t('apiKeys.actions.revoke') }}
          </Button>
        </template>
      </Dialog>
    </div>
  </SettingsLayout>
</template>

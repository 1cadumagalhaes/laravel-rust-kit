<script setup lang="ts">
import { ref } from 'vue';
import { Head, useForm } from '@inertiajs/vue3';
import { TriangleAlert } from 'lucide-vue-next';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardFooter from '@/components/ui/CardFooter.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Dialog from '@/components/ui/Dialog.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import type { AccountRole, AccountSettingsPageProps } from '@/types/tenancy';

const props = defineProps<AccountSettingsPageProps>();
const { t } = useI18n();

function roleLabel(role: AccountRole): string {
  const key = `org.role.${role}`;
  const label = t(key);
  return label === key ? role : label;
}

const profileForm = useForm({
  name: props.account.name,
  slug: props.account.slug,
});

const deleteForm = useForm({});
const deleteOpen = ref(false);

function submitProfile(): void {
  profileForm.put('/organizations/settings', { preserveScroll: true });
}

function confirmDelete(): void {
  deleteForm.delete('/organizations', {
    preserveScroll: true,
    onSuccess: () => {
      deleteOpen.value = false;
    },
  });
}
</script>

<template>
  <AppLayout>
    <Head :title="t('org.settings.title')" />

    <div class="flex flex-col gap-6">
      <header class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{{ t('org.settings.title') }}</h1>
        <p class="text-sm text-muted-foreground">{{ t('org.settings.description') }}</p>
      </header>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('org.settings.profileTitle') }}</CardTitle>
          <CardDescription class="flex flex-wrap items-center gap-2">
            <span>{{ props.account.name }}</span>
            <Badge variant="outline">{{ roleLabel(props.account.role) }}</Badge>
            <span class="text-xs">{{ t('org.settings.accountMode.' + props.accountMode) }}</span>
          </CardDescription>
        </CardHeader>

        <form class="grid gap-4" novalidate @submit.prevent="submitProfile">
          <CardContent class="grid gap-4">
            <div class="grid gap-2">
              <Label for="organization-name">{{ t('auth.name') }}</Label>
              <Input
                id="organization-name"
                v-model="profileForm.name"
                name="name"
                autocomplete="organization"
                :disabled="!props.canUpdate"
                :aria-invalid="profileForm.errors.name ? 'true' : undefined"
                :aria-describedby="profileForm.errors.name ? 'organization-name-error' : undefined"
              />
              <p
                v-if="profileForm.errors.name"
                id="organization-name-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {{ profileForm.errors.name }}
              </p>
            </div>

            <div class="grid gap-2">
              <Label for="organization-slug">{{ t('org.settings.slugLabel') }}</Label>
              <Input
                id="organization-slug"
                v-model="profileForm.slug"
                name="slug"
                class="font-mono tabular-nums"
                autocapitalize="none"
                autocorrect="off"
                spellcheck="false"
                :disabled="!props.canUpdate"
                :aria-invalid="profileForm.errors.slug ? 'true' : undefined"
                :aria-describedby="profileForm.errors.slug ? 'organization-slug-hint organization-slug-error' : 'organization-slug-hint'"
              />
              <p id="organization-slug-hint" class="text-sm text-muted-foreground">
                {{ t('org.settings.slugHint') }}
              </p>
              <p
                v-if="profileForm.errors.slug"
                id="organization-slug-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {{ profileForm.errors.slug }}
              </p>
            </div>

            <p v-if="!props.canUpdate" class="text-sm text-muted-foreground">
              {{ t('org.settings.cannotUpdate') }}
            </p>
          </CardContent>

          <CardFooter v-if="props.canUpdate">
            <Button type="submit" :disabled="profileForm.processing">
              {{ t('common.save') }}
            </Button>
          </CardFooter>
        </form>
      </Card>

      <Card class="border-destructive/60">
        <CardHeader>
          <CardTitle as="h2" class="flex items-center gap-2">
            <TriangleAlert class="size-5 shrink-0 text-destructive" aria-hidden="true" />
            {{ t('org.settings.dangerZoneTitle') }}
          </CardTitle>
          <CardDescription>
            {{ t('org.settings.dangerZoneDescription') }}
          </CardDescription>
        </CardHeader>

        <CardContent class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <p class="text-sm text-muted-foreground">
            <template v-if="props.canDelete">
              {{ t('org.settings.deleteWarning', { name: props.account.name }) }}
            </template>
            <template v-else> {{ t('org.settings.cannotDelete') }} </template>
          </p>

          <Button variant="destructive" :disabled="!props.canDelete" @click="deleteOpen = true">
            {{ t('common.delete') }}
          </Button>
        </CardContent>
      </Card>

      <Dialog
        v-model:open="deleteOpen"
        :title="t('org.settings.deleteDialogTitle')"
        :description="t('org.settings.deleteDialogDescription')"
      >
        <p class="text-sm text-muted-foreground">
          {{ t('org.settings.deleteDialogBody') }}
        </p>
        <p
          v-if="deleteForm.hasErrors"
          class="text-sm font-medium text-destructive"
          role="alert"
        >
          {{ t('org.settings.deleteError') }}
        </p>
        <template #footer>
          <Button variant="outline" @click="deleteOpen = false">{{ t('common.cancel') }}</Button>
          <Button variant="destructive" :disabled="deleteForm.processing" @click="confirmDelete">
            {{ t('common.delete') }}
          </Button>
        </template>
      </Dialog>
    </div>
  </AppLayout>
</template>

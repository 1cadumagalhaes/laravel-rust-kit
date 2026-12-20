<script setup lang="ts">
import { ref } from 'vue';
import { Head, useForm } from '@inertiajs/vue3';
import { CircleAlert, TriangleAlert } from 'lucide-vue-next';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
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
import type { OrganizationSettingsPageProps } from '@/types/pages';
import type { AccountRole } from '@/types/generated';

const props = defineProps<OrganizationSettingsPageProps>();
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

      <Alert v-if="props.status" variant="info" role="status">
        <CircleAlert class="mt-0.5 size-5 shrink-0 text-info" aria-hidden="true" />
        <AlertDescription class="text-foreground/90">{{ props.status }}</AlertDescription>
      </Alert>

      <Card>
        <CardHeader>
          <CardTitle as="h2">Organization profile</CardTitle>
          <CardDescription>
            {{ props.account.name }}
            <span class="ms-1 inline-flex rounded-md border border-border px-2 py-0.5 text-xs font-semibold tabular-nums">
              {{ roleLabel(props.account.role) }}
            </span>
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
              <Label for="organization-slug">Slug</Label>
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
                Used in organization URLs. Changing it breaks existing links.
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
              Your role cannot change the organization profile.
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
            Danger zone
          </CardTitle>
          <CardDescription>
            Deleting the organization removes its members, invitations, subscriptions and payment
            history. This cannot be undone.
          </CardDescription>
        </CardHeader>

        <CardContent class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <p class="text-sm text-muted-foreground">
            <template v-if="props.canDelete">
              Permanently removes {{ props.account.name }} and everything it owns.
            </template>
            <template v-else> Your role cannot delete this organization. </template>
          </p>

          <Button variant="destructive" :disabled="!props.canDelete" @click="deleteOpen = true">
            {{ t('common.delete') }}
          </Button>
        </CardContent>
      </Card>

      <Dialog
        v-model:open="deleteOpen"
        title="Delete organization"
        description="This permanently deletes the organization and all of its data."
      >
        <p class="text-sm text-muted-foreground">
          Members lose access immediately and the organization slug becomes available to other
          accounts. This action cannot be undone.
        </p>
        <p
          v-if="deleteForm.hasErrors"
          class="text-sm font-medium text-destructive"
          role="alert"
        >
          The organization could not be deleted. Try again.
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

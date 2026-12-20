<script lang="ts">
  import { useForm } from '@inertiajs/svelte';
  import { untrack } from 'svelte';
  import { TriangleAlert } from '@lucide/svelte';
  import AppLayout from '@/layouts/AppLayout.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Card from '@/components/ui/Card.svelte';
  import CardContent from '@/components/ui/CardContent.svelte';
  import CardDescription from '@/components/ui/CardDescription.svelte';
  import CardFooter from '@/components/ui/CardFooter.svelte';
  import CardHeader from '@/components/ui/CardHeader.svelte';
  import CardTitle from '@/components/ui/CardTitle.svelte';
  import Dialog from '@/components/ui/Dialog.svelte';
  import Input from '@/components/ui/Input.svelte';
  import Label from '@/components/ui/Label.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import type {
    AccountMode,
    AccountRole,
    AccountSettingsPageProps,
  } from '@/types/tenancy';

  let { account, accountMode, canUpdate, canDelete }: AccountSettingsPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;

  const ACCOUNT_MODE_LABELS: Record<AccountMode, string> = {
    personal_only: 'Personal accounts only',
    organizations_only: 'Organization accounts only',
    both: 'Personal and organization accounts',
  };

  function roleLabel(role: AccountRole): string {
    const key = `org.role.${role}`;
    const label = t(key);
    return label === key ? role : label;
  }

  const initialProfile = untrack(() => ({ name: account.name, slug: account.slug }));
  const profileForm = useForm(initialProfile);

  const deleteForm = useForm({});
  let deleteOpen = $state(false);

  function submitProfile(): void {
    profileForm.put('/organizations/settings', { preserveScroll: true });
  }

  function confirmDelete(): void {
    deleteForm.delete('/organizations', {
      preserveScroll: true,
      onSuccess: () => {
        deleteOpen = false;
      },
    });
  }
</script>

<svelte:head>
  <title>{t('org.settings.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="grid gap-1">
      <h1 class="text-2xl font-semibold tracking-tight">{t('org.settings.title')}</h1>
      <p class="text-sm text-muted-foreground">{t('org.settings.description')}</p>
    </header>

    <Card>
      <CardHeader>
        <CardTitle as="h2">Organization profile</CardTitle>
        <CardDescription>
          {account.name}
          <span
            class="ms-1 inline-flex rounded-md border border-border px-2 py-0.5 text-xs font-semibold tabular-nums"
          >
            {roleLabel(account.role)}
          </span>
          <span class="ms-2 text-xs text-muted-foreground">
            {ACCOUNT_MODE_LABELS[accountMode]}
          </span>
        </CardDescription>
      </CardHeader>

      <form
        class="grid gap-4"
        novalidate
        onsubmit={(event) => {
          event.preventDefault();
          submitProfile();
        }}
      >
        <CardContent class="grid gap-4">
          <div class="grid gap-2">
            <Label for="organization-name">{t('auth.name')}</Label>
            <Input
              id="organization-name"
              bind:value={profileForm.name}
              name="name"
              autocomplete="organization"
              disabled={!canUpdate}
              aria-invalid={profileForm.errors.name ? 'true' : undefined}
              aria-describedby={profileForm.errors.name ? 'organization-name-error' : undefined}
            />
            {#if profileForm.errors.name}
              <p
                id="organization-name-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {profileForm.errors.name}
              </p>
            {/if}
          </div>

          <div class="grid gap-2">
            <Label for="organization-slug">Slug</Label>
            <Input
              id="organization-slug"
              bind:value={profileForm.slug}
              name="slug"
              class="font-mono tabular-nums"
              autocapitalize="none"
              autocorrect="off"
              spellcheck="false"
              disabled={!canUpdate}
              aria-invalid={profileForm.errors.slug ? 'true' : undefined}
              aria-describedby={profileForm.errors.slug
                ? 'organization-slug-hint organization-slug-error'
                : 'organization-slug-hint'}
            />
            <p id="organization-slug-hint" class="text-sm text-muted-foreground">
              Used in organization URLs. Changing it breaks existing links.
            </p>
            {#if profileForm.errors.slug}
              <p
                id="organization-slug-error"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {profileForm.errors.slug}
              </p>
            {/if}
          </div>

          {#if !canUpdate}
            <p class="text-sm text-muted-foreground">
              Your role cannot change the organization profile.
            </p>
          {/if}
        </CardContent>

        {#if canUpdate}
          <CardFooter>
            <Button type="submit" disabled={profileForm.processing}>
              {t('common.save')}
            </Button>
          </CardFooter>
        {/if}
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
          {#if canDelete}
            Permanently removes {account.name} and everything it owns.
          {:else}
            Your role cannot delete this organization.
          {/if}
        </p>

        <Button variant="destructive" disabled={!canDelete} onclick={() => (deleteOpen = true)}>
          {t('common.delete')}
        </Button>
      </CardContent>
    </Card>

    <Dialog
      bind:open={deleteOpen}
      title="Delete organization"
      description="This permanently deletes the organization and all of its data."
    >
      <p class="text-sm text-muted-foreground">
        Members lose access immediately and the organization slug becomes available to other
        accounts. This action cannot be undone.
      </p>
      {#if deleteForm.hasErrors}
        <p class="text-sm font-medium text-destructive" role="alert">
          The organization could not be deleted. Try again.
        </p>
      {/if}
      {#snippet footer()}
        <Button variant="outline" onclick={() => (deleteOpen = false)}>{t('common.cancel')}</Button>
        <Button variant="destructive" disabled={deleteForm.processing} onclick={confirmDelete}>
          {t('common.delete')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</AppLayout>

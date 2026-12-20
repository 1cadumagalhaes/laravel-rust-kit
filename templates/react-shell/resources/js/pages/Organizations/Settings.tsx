import { useState } from 'react';
import { Head, useForm } from '@inertiajs/react';
import { TriangleAlert } from 'lucide-react';
import {
  Button,
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
  Dialog,
  Input,
  Label,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import AppLayout from '@/layouts/AppLayout';
import type { AccountMode, AccountRole } from '@/types/generated';
import type { AccountSettingsPageProps } from '@/types/tenancy';

const ACCOUNT_MODE_LABELS: Record<AccountMode, string> = {
  personal_only: 'Personal accounts only',
  organizations_only: 'Organization accounts only',
  both: 'Personal and organization accounts',
};

export default function OrganizationSettings({
  account,
  accountMode,
  canUpdate,
  canDelete,
}: AccountSettingsPageProps) {
  const { t } = useI18n();

  const [deleteOpen, setDeleteOpen] = useState(false);

  const profileForm = useForm({
    name: account.name,
    slug: account.slug,
  });

  const deleteForm = useForm({});

  function roleLabel(role: AccountRole): string {
    const key = `org.role.${role}`;
    const label = t(key);
    return label === key ? role : label;
  }

  function submitProfile(): void {
    profileForm.put('/organizations/settings', { preserveScroll: true });
  }

  function confirmDelete(): void {
    deleteForm.delete('/organizations', {
      preserveScroll: true,
      onSuccess: () => {
        setDeleteOpen(false);
      },
    });
  }

  return (
    <AppLayout>
      <Head title={t('org.settings.title')} />

      <div className="flex flex-col gap-6">
        <header className="grid gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t('org.settings.title')}</h1>
          <p className="text-sm text-muted-foreground">{t('org.settings.description')}</p>
        </header>

        <Card>
          <CardHeader>
            <CardTitle as="h2">Organization profile</CardTitle>
            <CardDescription>
              {account.name}
              <span className="ms-1 inline-flex rounded-md border border-border px-2 py-0.5 text-xs font-semibold tabular-nums">
                {roleLabel(account.role)}
              </span>
              <span className="ms-2 text-xs text-muted-foreground">
                {ACCOUNT_MODE_LABELS[accountMode]}
              </span>
            </CardDescription>
          </CardHeader>

          <form
            className="grid gap-4"
            noValidate
            onSubmit={(event) => {
              event.preventDefault();
              submitProfile();
            }}
          >
            <CardContent className="grid gap-4">
              <div className="grid gap-2">
                <Label htmlFor="organization-name">{t('auth.name')}</Label>
                <Input
                  id="organization-name"
                  name="name"
                  autoComplete="organization"
                  disabled={!canUpdate}
                  value={profileForm.data.name}
                  aria-invalid={profileForm.errors.name ? 'true' : undefined}
                  aria-describedby={
                    profileForm.errors.name ? 'organization-name-error' : undefined
                  }
                  onChange={(event) => {
                    profileForm.setData('name', event.target.value);
                  }}
                />
                {profileForm.errors.name ? (
                  <p
                    id="organization-name-error"
                    role="alert"
                    className="text-sm font-medium text-destructive"
                  >
                    {profileForm.errors.name}
                  </p>
                ) : null}
              </div>

              <div className="grid gap-2">
                <Label htmlFor="organization-slug">Slug</Label>
                <Input
                  id="organization-slug"
                  name="slug"
                  className="font-mono tabular-nums"
                  autoCapitalize="none"
                  autoCorrect="off"
                  spellCheck={false}
                  disabled={!canUpdate}
                  value={profileForm.data.slug}
                  aria-invalid={profileForm.errors.slug ? 'true' : undefined}
                  aria-describedby={
                    profileForm.errors.slug
                      ? 'organization-slug-hint organization-slug-error'
                      : 'organization-slug-hint'
                  }
                  onChange={(event) => {
                    profileForm.setData('slug', event.target.value);
                  }}
                />
                <p id="organization-slug-hint" className="text-sm text-muted-foreground">
                  Used in organization URLs. Changing it breaks existing links.
                </p>
                {profileForm.errors.slug ? (
                  <p
                    id="organization-slug-error"
                    role="alert"
                    className="text-sm font-medium text-destructive"
                  >
                    {profileForm.errors.slug}
                  </p>
                ) : null}
              </div>

              {!canUpdate ? (
                <p className="text-sm text-muted-foreground">
                  Your role cannot change the organization profile.
                </p>
              ) : null}
            </CardContent>

            {canUpdate ? (
              <CardFooter>
                <Button type="submit" disabled={profileForm.processing}>
                  {t('common.save')}
                </Button>
              </CardFooter>
            ) : null}
          </form>
        </Card>

        <Card className="border-destructive/60">
          <CardHeader>
            <CardTitle as="h2" className="flex items-center gap-2">
              <TriangleAlert className="size-5 shrink-0 text-destructive" aria-hidden="true" />
              Danger zone
            </CardTitle>
            <CardDescription>
              Deleting the organization removes its members, invitations, subscriptions and payment
              history. This cannot be undone.
            </CardDescription>
          </CardHeader>

          <CardContent className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <p className="text-sm text-muted-foreground">
              {canDelete ? (
                <>Permanently removes {account.name} and everything it owns.</>
              ) : (
                <>Your role cannot delete this organization.</>
              )}
            </p>

            <Button variant="destructive" disabled={!canDelete} onClick={() => setDeleteOpen(true)}>
              {t('common.delete')}
            </Button>
          </CardContent>
        </Card>

        <Dialog
          open={deleteOpen}
          onOpenChange={setDeleteOpen}
          title="Delete organization"
          description="This permanently deletes the organization and all of its data."
          footer={
            <>
              <Button variant="outline" onClick={() => setDeleteOpen(false)}>
                {t('common.cancel')}
              </Button>
              <Button
                variant="destructive"
                disabled={deleteForm.processing}
                onClick={confirmDelete}
              >
                {t('common.delete')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">
            Members lose access immediately and the organization slug becomes available to other
            accounts. This action cannot be undone.
          </p>
          {deleteForm.hasErrors ? (
            <p className="text-sm font-medium text-destructive" role="alert">
              The organization could not be deleted. Try again.
            </p>
          ) : null}
        </Dialog>
      </div>
    </AppLayout>
  );
}

<script lang="ts">
  import { router, useForm } from '@inertiajs/svelte';
  import {
    Archive,
    ArchiveRestore,
    FolderKanban,
    Info,
    Plus,
    Trash2,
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
  import AppLayout from '@/layouts/AppLayout.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import type { ProjectDto, ProjectsIndexPageProps } from '@/types/projects';

  let { projects, canManage }: ProjectsIndexPageProps = $props();

  const i18n = useI18n();
  const t = i18n.t;
  const formatDate = i18n.formatDate;

  const createForm = useForm({
    name: '',
    description: '',
  });

  let pendingActionId = $state<string | null>(null);
  let deleteDialogOpen = $state(false);
  let projectToDelete = $state<ProjectDto | null>(null);
  let deleting = $state(false);
  let actionError = $state<string | null>(null);

  const activeCount = $derived(projects.filter((project) => project.status === 'active').length);

  function submitCreate(): void {
    actionError = null;
    createForm.post('/projects', {
      preserveScroll: true,
      onSuccess: () => {
        createForm.reset();
      },
    });
  }

  function toggleProject(project: ProjectDto): void {
    if (!canManage) {
      return;
    }
    actionError = null;
    pendingActionId = project.id;
    router.post(
      `/projects/${encodeURIComponent(project.id)}/toggle`,
      {},
      {
        preserveScroll: true,
        onError: () => {
          actionError = t('projects.errors.toggle');
        },
        onFinish: () => {
          pendingActionId = null;
        },
      },
    );
  }

  function requestDelete(project: ProjectDto): void {
    projectToDelete = project;
    deleteDialogOpen = true;
  }

  function confirmDelete(): void {
    const target = projectToDelete;
    if (!target || !canManage) {
      return;
    }
    actionError = null;
    deleting = true;
    router.delete(`/projects/${encodeURIComponent(target.id)}`, {
      preserveScroll: true,
      onSuccess: () => {
        deleteDialogOpen = false;
        projectToDelete = null;
      },
      onError: () => {
        actionError = t('projects.errors.delete');
      },
      onFinish: () => {
        deleting = false;
      },
    });
  }
</script>

<svelte:head>
  <title>{t('projects.title')}</title>
</svelte:head>

<AppLayout>
  <div class="flex flex-col gap-6">
    <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div class="grid gap-1">
        <h1 class="text-2xl font-semibold tracking-tight">{t('projects.title')}</h1>
        <p class="text-sm text-muted-foreground">{t('projects.description')}</p>
      </div>
      <div class="flex items-center gap-2">
        <Badge variant="secondary" class="tabular-nums">
          {t('projects.activeCount', { count: activeCount })}
        </Badge>
        <Badge variant="outline" class="tabular-nums">
          {t('projects.totalCount', { count: projects.length })}
        </Badge>
      </div>
    </header>

    <div role="note">
      <Alert variant="default">
        <Info class="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <AlertDescription class="text-muted-foreground">
          {t('projects.sampleNote')}
        </AlertDescription>
      </Alert>
    </div>

    {#if actionError}
      <div role="alert">
        <Alert variant="destructive">
          <AlertDescription>{actionError}</AlertDescription>
        </Alert>
      </div>
    {/if}

    {#if canManage}
      <Card>
        <CardHeader>
          <CardTitle as="h2">{t('projects.create.title')}</CardTitle>
          <CardDescription>{t('projects.create.description')}</CardDescription>
        </CardHeader>
        <CardContent>
          <form
            class="grid gap-4 sm:grid-cols-12"
            novalidate
            onsubmit={(event) => {
              event.preventDefault();
              submitCreate();
            }}
          >
            <div class="grid gap-2 sm:col-span-5">
              <Label for="project-name">{t('projects.fields.name')}</Label>
              <Input
                id="project-name"
                bind:value={createForm.name}
                name="name"
                maxlength={120}
                placeholder={t('projects.fields.namePlaceholder')}
                aria-invalid={createForm.errors.name ? 'true' : undefined}
                aria-describedby={createForm.errors.name ? 'project-name-error' : undefined}
                disabled={createForm.processing}
                required
              />
              {#if createForm.errors.name}
                <p id="project-name-error" role="alert" class="text-sm font-medium text-destructive">
                  {createForm.errors.name}
                </p>
              {/if}
            </div>

            <div class="grid gap-2 sm:col-span-5">
              <Label for="project-description">{t('projects.fields.description')}</Label>
              <Input
                id="project-description"
                bind:value={createForm.description}
                name="description"
                maxlength={500}
                placeholder={t('projects.fields.descriptionPlaceholder')}
                aria-invalid={createForm.errors.description ? 'true' : undefined}
                aria-describedby={createForm.errors.description ? 'project-description-error' : undefined}
                disabled={createForm.processing}
              />
              {#if createForm.errors.description}
                <p
                  id="project-description-error"
                  role="alert"
                  class="text-sm font-medium text-destructive"
                >
                  {createForm.errors.description}
                </p>
              {/if}
            </div>

            <div class="flex items-end sm:col-span-2">
              <Button
                type="submit"
                class="w-full"
                disabled={createForm.processing || createForm.name.trim() === ''}
              >
                <Plus class="size-4 shrink-0" aria-hidden="true" />
                {t('projects.create.submit')}
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>
    {/if}

    <Card>
      <CardHeader>
        <CardTitle as="h2">{t('projects.list.title')}</CardTitle>
        <CardDescription>
          {t('projects.list.description')}
        </CardDescription>
      </CardHeader>

      <CardContent>
        {#if projects.length === 0}
          <div
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center"
          >
            <FolderKanban class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">{t('projects.empty.title')}</p>
            <p class="text-sm text-muted-foreground">{t('projects.empty.description')}</p>
          </div>
        {:else}
          <ul class="grid gap-3">
            {#each projects as project (project.id)}
              <li
                class="flex flex-col gap-3 rounded-lg border border-border p-4 sm:flex-row sm:items-center sm:justify-between"
              >
                <div class="grid min-w-0 gap-1">
                  <div class="flex flex-wrap items-center gap-2">
                    <h3 class="truncate text-sm font-semibold text-foreground">{project.name}</h3>
                    <Badge variant={project.status === 'active' ? 'success' : 'secondary'}>
                      {project.status === 'active'
                        ? t('projects.status.active')
                        : t('projects.status.archived')}
                    </Badge>
                  </div>
                  {#if project.description}
                    <p class="text-sm text-muted-foreground">
                      {project.description}
                    </p>
                  {/if}
                  <p class="text-xs text-muted-foreground tabular-nums">
                    {t('projects.updatedAt', { date: formatDate(project.updatedAt) || '—' })}
                  </p>
                </div>

                {#if canManage}
                  <div class="flex shrink-0 flex-wrap items-center gap-2">
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={pendingActionId === project.id}
                      onclick={() => toggleProject(project)}
                    >
                      {#if project.status === 'active'}
                        <Archive class="size-4" aria-hidden="true" />
                      {:else}
                        <ArchiveRestore class="size-4" aria-hidden="true" />
                      {/if}
                      {project.status === 'active'
                        ? t('projects.actions.archive')
                        : t('projects.actions.restore')}
                    </Button>
                    <Button
                      variant="destructive"
                      size="sm"
                      disabled={pendingActionId === project.id}
                      onclick={() => requestDelete(project)}
                    >
                      <Trash2 class="size-4" aria-hidden="true" />
                      {t('common.delete')}
                    </Button>
                  </div>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </CardContent>
    </Card>

    <Dialog
      bind:open={deleteDialogOpen}
      title={t('projects.delete.title')}
      description={projectToDelete
        ? t('projects.delete.description', { name: projectToDelete.name })
        : ''}
      closeLabel={t('app.close')}
    >
      <p class="text-sm text-muted-foreground">{t('projects.delete.warning')}</p>
      {#snippet footer()}
        <Button
          variant="outline"
          disabled={deleting}
          onclick={() => {
            deleteDialogOpen = false;
          }}
        >
          {t('common.cancel')}
        </Button>
        <Button variant="destructive" disabled={deleting} onclick={confirmDelete}>
          {t('projects.delete.confirm')}
        </Button>
      {/snippet}
    </Dialog>
  </div>
</AppLayout>

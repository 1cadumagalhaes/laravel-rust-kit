import { useState } from 'react';
import { Head, router, useForm } from '@inertiajs/react';
import { Archive, ArchiveRestore, FolderKanban, Info, Plus, Trash2 } from 'lucide-react';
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
} from '@/components/ui';
import AppLayout from '@/layouts/AppLayout';
import { useI18n } from '@/hooks/useI18n';
import type { ProjectDto, ProjectsIndexPageProps } from '@/types/projects';

export function ProjectsIndex(props: ProjectsIndexPageProps) {
  const { t, formatDate } = useI18n();

  const createForm = useForm({
    name: '',
    description: '',
  });

  const [pendingActionId, setPendingActionId] = useState<string | null>(null);
  const [deleteDialogOpen, setDeleteDialogOpen] = useState(false);
  const [projectToDelete, setProjectToDelete] = useState<ProjectDto | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);

  const activeCount = props.projects.filter((project) => project.status === 'active').length;

  function submitCreate(): void {
    setActionError(null);
    createForm.post('/projects', {
      preserveScroll: true,
      onSuccess: () => {
        createForm.reset();
      },
    });
  }

  function toggleProject(project: ProjectDto): void {
    if (!props.canManage) {
      return;
    }
    setActionError(null);
    setPendingActionId(project.id);
    router.post(
      `/projects/${encodeURIComponent(project.id)}/toggle`,
      {},
      {
        preserveScroll: true,
        onError: () => {
          setActionError(t('projects.errors.toggle'));
        },
        onFinish: () => {
          setPendingActionId(null);
        },
      },
    );
  }

  function requestDelete(project: ProjectDto): void {
    setProjectToDelete(project);
    setDeleteDialogOpen(true);
  }

  function confirmDelete(): void {
    const target = projectToDelete;
    if (!target || !props.canManage) {
      return;
    }
    setActionError(null);
    setDeleting(true);
    router.delete(`/projects/${encodeURIComponent(target.id)}`, {
      preserveScroll: true,
      onSuccess: () => {
        setDeleteDialogOpen(false);
        setProjectToDelete(null);
      },
      onError: () => {
        setActionError(t('projects.errors.delete'));
      },
      onFinish: () => {
        setDeleting(false);
      },
    });
  }

  return (
    <AppLayout>
      <Head title={t('projects.title')} />

      <div className="flex flex-col gap-6">
        <header className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="grid gap-1">
            <h1 className="text-2xl font-semibold tracking-tight">{t('projects.title')}</h1>
            <p className="text-sm text-muted-foreground">{t('projects.description')}</p>
          </div>
          <div className="flex items-center gap-2">
            <Badge variant="secondary" className="tabular-nums">
              {t('projects.activeCount', { count: activeCount })}
            </Badge>
            <Badge variant="outline" className="tabular-nums">
              {t('projects.totalCount', { count: props.projects.length })}
            </Badge>
          </div>
        </header>

        <Alert variant="default" role="note">
          <Info className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          <AlertDescription className="text-muted-foreground">
            {t('projects.sampleNote')}
          </AlertDescription>
        </Alert>

        {actionError ? (
          <Alert variant="destructive" role="alert">
            <AlertDescription>{actionError}</AlertDescription>
          </Alert>
        ) : null}

        {props.canManage ? (
          <Card>
            <CardHeader>
              <CardTitle as="h2">{t('projects.create.title')}</CardTitle>
              <CardDescription>{t('projects.create.description')}</CardDescription>
            </CardHeader>
            <CardContent>
              <form
                className="grid gap-4 sm:grid-cols-12"
                noValidate
                onSubmit={(event) => {
                  event.preventDefault();
                  submitCreate();
                }}
              >
                <div className="grid gap-2 sm:col-span-5">
                  <Label htmlFor="project-name">{t('projects.fields.name')}</Label>
                  <Input
                    id="project-name"
                    value={createForm.data.name}
                    onChange={(event) => createForm.setData('name', event.target.value)}
                    name="name"
                    maxLength={120}
                    placeholder={t('projects.fields.namePlaceholder')}
                    aria-invalid={createForm.errors.name ? 'true' : undefined}
                    disabled={createForm.processing}
                    required
                  />
                  {createForm.errors.name ? (
                    <p role="alert" className="text-sm font-medium text-destructive">
                      {createForm.errors.name}
                    </p>
                  ) : null}
                </div>

                <div className="grid gap-2 sm:col-span-5">
                  <Label htmlFor="project-description">{t('projects.fields.description')}</Label>
                  <Input
                    id="project-description"
                    value={createForm.data.description}
                    onChange={(event) => createForm.setData('description', event.target.value)}
                    name="description"
                    maxLength={500}
                    placeholder={t('projects.fields.descriptionPlaceholder')}
                    aria-invalid={createForm.errors.description ? 'true' : undefined}
                    disabled={createForm.processing}
                  />
                  {createForm.errors.description ? (
                    <p role="alert" className="text-sm font-medium text-destructive">
                      {createForm.errors.description}
                    </p>
                  ) : null}
                </div>

                <div className="flex items-end sm:col-span-2">
                  <Button
                    type="submit"
                    className="w-full"
                    disabled={createForm.processing || createForm.data.name.trim() === ''}
                  >
                    <Plus className="size-4 shrink-0" aria-hidden="true" />
                    {t('projects.create.submit')}
                  </Button>
                </div>
              </form>
            </CardContent>
          </Card>
        ) : null}

        <Card>
          <CardHeader>
            <CardTitle as="h2">{t('projects.list.title')}</CardTitle>
            <CardDescription>{t('projects.list.description')}</CardDescription>
          </CardHeader>

          <CardContent>
            {props.projects.length === 0 ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center">
                <FolderKanban className="size-6 text-muted-foreground" aria-hidden="true" />
                <p className="text-sm font-medium text-foreground">{t('projects.empty.title')}</p>
                <p className="text-sm text-muted-foreground">{t('projects.empty.description')}</p>
              </div>
            ) : (
              <ul className="grid gap-3">
                {props.projects.map((project) => (
                  <li
                    key={project.id}
                    className="flex flex-col gap-3 rounded-lg border border-border p-4 sm:flex-row sm:items-center sm:justify-between"
                  >
                    <div className="grid min-w-0 gap-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <h3 className="truncate text-sm font-semibold text-foreground">
                          {project.name}
                        </h3>
                        <Badge variant={project.status === 'active' ? 'success' : 'secondary'}>
                          {project.status === 'active'
                            ? t('projects.status.active')
                            : t('projects.status.archived')}
                        </Badge>
                      </div>
                      {project.description ? (
                        <p className="text-sm text-muted-foreground">{project.description}</p>
                      ) : null}
                      <p className="text-xs text-muted-foreground tabular-nums">
                        {t('projects.updatedAt', { date: formatDate(project.updatedAt) || '—' })}
                      </p>
                    </div>

                    {props.canManage ? (
                      <div className="flex shrink-0 flex-wrap items-center gap-2">
                        <Button
                          variant="outline"
                          size="sm"
                          disabled={pendingActionId === project.id}
                          onClick={() => toggleProject(project)}
                        >
                          {project.status === 'active' ? (
                            <Archive className="size-4" aria-hidden="true" />
                          ) : (
                            <ArchiveRestore className="size-4" aria-hidden="true" />
                          )}
                          {project.status === 'active'
                            ? t('projects.actions.archive')
                            : t('projects.actions.restore')}
                        </Button>
                        <Button
                          variant="destructive"
                          size="sm"
                          disabled={pendingActionId === project.id}
                          onClick={() => requestDelete(project)}
                        >
                          <Trash2 className="size-4" aria-hidden="true" />
                          {t('common.delete')}
                        </Button>
                      </div>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
          </CardContent>
        </Card>

        <Dialog
          open={deleteDialogOpen}
          onOpenChange={setDeleteDialogOpen}
          title={t('projects.delete.title')}
          description={
            projectToDelete
              ? t('projects.delete.description', { name: projectToDelete.name })
              : ''
          }
          closeLabel={t('app.close')}
          footer={
            <>
              <Button variant="outline" disabled={deleting} onClick={() => setDeleteDialogOpen(false)}>
                {t('common.cancel')}
              </Button>
              <Button variant="destructive" disabled={deleting} onClick={confirmDelete}>
                {t('projects.delete.confirm')}
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted-foreground">{t('projects.delete.warning')}</p>
        </Dialog>
      </div>
    </AppLayout>
  );
}

export default ProjectsIndex;

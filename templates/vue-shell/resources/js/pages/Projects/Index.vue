<script setup lang="ts">
import { computed, ref } from 'vue';
import { Head, router, useForm } from '@inertiajs/vue3';
import {
  Archive,
  ArchiveRestore,
  FolderKanban,
  Info,
  Plus,
  Trash2,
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
import AppLayout from '@/layouts/AppLayout.vue';
import { useI18n } from '@/composables/useI18n';
import type { ProjectDto, ProjectsIndexPageProps } from '@/types/projects';

const props = defineProps<ProjectsIndexPageProps>();
const { t, formatDate } = useI18n();

const createForm = useForm({
  name: '',
  description: '',
});

const pendingActionId = ref<string | null>(null);
const deleteDialogOpen = ref(false);
const projectToDelete = ref<ProjectDto | null>(null);
const deleting = ref(false);
const actionError = ref<string | null>(null);

const activeCount = computed(
  () => props.projects.filter((project) => project.status === 'active').length,
);

function submitCreate(): void {
  actionError.value = null;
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
  actionError.value = null;
  pendingActionId.value = project.id;
  router.post(
    `/projects/${encodeURIComponent(project.id)}/toggle`,
    {},
    {
      preserveScroll: true,
      onError: () => {
        actionError.value = t('projects.errors.toggle');
      },
      onFinish: () => {
        pendingActionId.value = null;
      },
    },
  );
}

function requestDelete(project: ProjectDto): void {
  projectToDelete.value = project;
  deleteDialogOpen.value = true;
}

function confirmDelete(): void {
  const target = projectToDelete.value;
  if (!target || !props.canManage) {
    return;
  }
  actionError.value = null;
  deleting.value = true;
  router.delete(`/projects/${encodeURIComponent(target.id)}`, {
    preserveScroll: true,
    onSuccess: () => {
      deleteDialogOpen.value = false;
      projectToDelete.value = null;
    },
    onError: () => {
      actionError.value = t('projects.errors.delete');
    },
    onFinish: () => {
      deleting.value = false;
    },
  });
}
</script>

<template>
  <AppLayout>
    <Head :title="t('projects.title')" />

    <div class="flex flex-col gap-6">
      <header class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div class="grid gap-1">
          <h1 class="text-2xl font-semibold tracking-tight">{{ t('projects.title') }}</h1>
          <p class="text-sm text-muted-foreground">{{ t('projects.description') }}</p>
        </div>
        <div class="flex items-center gap-2">
          <Badge variant="secondary" class="tabular-nums">
            {{ t('projects.activeCount', { count: activeCount }) }}
          </Badge>
          <Badge variant="outline" class="tabular-nums">
            {{ t('projects.totalCount', { count: props.projects.length }) }}
          </Badge>
        </div>
      </header>

      <Alert variant="default" role="note">
        <Info class="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <AlertDescription class="text-muted-foreground">
          {{ t('projects.sampleNote') }}
        </AlertDescription>
      </Alert>

      <Alert v-if="actionError" variant="destructive" role="alert">
        <AlertDescription>{{ actionError }}</AlertDescription>
      </Alert>

      <Card v-if="props.canManage">
        <CardHeader>
          <CardTitle as="h2">{{ t('projects.create.title') }}</CardTitle>
          <CardDescription>{{ t('projects.create.description') }}</CardDescription>
        </CardHeader>
        <CardContent>
          <form class="grid gap-4 sm:grid-cols-12" novalidate @submit.prevent="submitCreate">
            <div class="grid gap-2 sm:col-span-5">
              <Label for="project-name">{{ t('projects.fields.name') }}</Label>
              <Input
                id="project-name"
                v-model="createForm.name"
                name="name"
                maxlength="120"
                :placeholder="t('projects.fields.namePlaceholder')"
                :aria-invalid="createForm.errors.name ? 'true' : undefined"
                :disabled="createForm.processing"
                required
              />
              <p
                v-if="createForm.errors.name"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {{ createForm.errors.name }}
              </p>
            </div>

            <div class="grid gap-2 sm:col-span-5">
              <Label for="project-description">{{ t('projects.fields.description') }}</Label>
              <Input
                id="project-description"
                v-model="createForm.description"
                name="description"
                maxlength="500"
                :placeholder="t('projects.fields.descriptionPlaceholder')"
                :aria-invalid="createForm.errors.description ? 'true' : undefined"
                :disabled="createForm.processing"
              />
              <p
                v-if="createForm.errors.description"
                role="alert"
                class="text-sm font-medium text-destructive"
              >
                {{ createForm.errors.description }}
              </p>
            </div>

            <div class="flex items-end sm:col-span-2">
              <Button
                type="submit"
                class="w-full"
                :disabled="createForm.processing || createForm.name.trim() === ''"
              >
                <Plus class="size-4 shrink-0" aria-hidden="true" />
                {{ t('projects.create.submit') }}
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle as="h2">{{ t('projects.list.title') }}</CardTitle>
          <CardDescription>
            {{ t('projects.list.description') }}
          </CardDescription>
        </CardHeader>

        <CardContent>
          <div
            v-if="props.projects.length === 0"
            class="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border px-6 py-12 text-center"
          >
            <FolderKanban class="size-6 text-muted-foreground" aria-hidden="true" />
            <p class="text-sm font-medium text-foreground">{{ t('projects.empty.title') }}</p>
            <p class="text-sm text-muted-foreground">{{ t('projects.empty.description') }}</p>
          </div>

          <ul v-else class="grid gap-3">
            <li
              v-for="project in props.projects"
              :key="project.id"
              class="flex flex-col gap-3 rounded-lg border border-border p-4 sm:flex-row sm:items-center sm:justify-between"
            >
              <div class="grid min-w-0 gap-1">
                <div class="flex flex-wrap items-center gap-2">
                  <h3 class="truncate text-sm font-semibold text-foreground">{{ project.name }}</h3>
                  <Badge :variant="project.status === 'active' ? 'success' : 'secondary'">
                    {{
                      project.status === 'active'
                        ? t('projects.status.active')
                        : t('projects.status.archived')
                    }}
                  </Badge>
                </div>
                <p v-if="project.description" class="text-sm text-muted-foreground">
                  {{ project.description }}
                </p>
                <p class="text-xs text-muted-foreground tabular-nums">
                  {{ t('projects.updatedAt', { date: formatDate(project.updatedAt) || '—' }) }}
                </p>
              </div>

              <div v-if="props.canManage" class="flex shrink-0 flex-wrap items-center gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  :disabled="pendingActionId === project.id"
                  @click="toggleProject(project)"
                >
                  <Archive v-if="project.status === 'active'" class="size-4" aria-hidden="true" />
                  <ArchiveRestore v-else class="size-4" aria-hidden="true" />
                  {{
                    project.status === 'active'
                      ? t('projects.actions.archive')
                      : t('projects.actions.restore')
                  }}
                </Button>
                <Button
                  variant="destructive"
                  size="sm"
                  :disabled="pendingActionId === project.id"
                  @click="requestDelete(project)"
                >
                  <Trash2 class="size-4" aria-hidden="true" />
                  {{ t('common.delete') }}
                </Button>
              </div>
            </li>
          </ul>
        </CardContent>
      </Card>

      <Dialog
        v-model:open="deleteDialogOpen"
        :title="t('projects.delete.title')"
        :description="
          projectToDelete
            ? t('projects.delete.description', { name: projectToDelete.name })
            : ''
        "
        :close-label="t('app.close')"
      >
        <p class="text-sm text-muted-foreground">{{ t('projects.delete.warning') }}</p>
        <template #footer>
          <Button variant="outline" :disabled="deleting" @click="deleteDialogOpen = false">
            {{ t('common.cancel') }}
          </Button>
          <Button variant="destructive" :disabled="deleting" @click="confirmDelete">
            {{ t('projects.delete.confirm') }}
          </Button>
        </template>
      </Dialog>
    </div>
  </AppLayout>
</template>

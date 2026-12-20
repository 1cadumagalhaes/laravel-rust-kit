<script setup lang="ts">
import { computed, ref, type Component } from 'vue';
import { Head, router, useForm } from '@inertiajs/vue3';
import { RadioGroupItem, RadioGroupRoot } from 'reka-ui';
import {
  ArrowLeft,
  ArrowRight,
  Building2,
  Check,
  CircleCheck,
  FolderPlus,
  Loader2,
  Mail,
  Monitor,
  Moon,
  Palette,
  Sun,
  UserRound,
} from 'lucide-vue-next';
import AppLayout from '@/layouts/AppLayout.vue';
import Alert from '@/components/ui/Alert.vue';
import AlertDescription from '@/components/ui/AlertDescription.vue';
import Badge from '@/components/ui/Badge.vue';
import Button from '@/components/ui/Button.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import CardDescription from '@/components/ui/CardDescription.vue';
import CardFooter from '@/components/ui/CardFooter.vue';
import CardHeader from '@/components/ui/CardHeader.vue';
import CardTitle from '@/components/ui/CardTitle.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Select from '@/components/ui/Select.vue';
import type { SelectOption } from '@/components/ui';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import { isThemePreset, useTheme, type ThemePresetMeta } from '@/composables/useTheme';
import type { OnboardingPageProps, ThemePreference, ThemePreset } from '@/types/pages';

const STEP_STORAGE_KEY = 'vue-shell:onboarding-step';
const COMPLETED_STORAGE_KEY = 'vue-shell:onboarding-completed';
const TOTAL_STEPS = 4;

const props = defineProps<OnboardingPageProps>();
const { t } = useI18n();
const { accounts, shell } = useShell();
const { theme, preset, presets, resolvedTheme, setTheme, setPreset } = useTheme();

function readStoredStep(): number {
  if (typeof window === 'undefined' || typeof window.sessionStorage === 'undefined') {
    return 1;
  }
  try {
    const raw = window.sessionStorage.getItem(STEP_STORAGE_KEY);
    const parsed = raw ? Number.parseInt(raw, 10) : 1;
    return Number.isFinite(parsed) && parsed >= 1 && parsed <= TOTAL_STEPS ? parsed : 1;
  } catch {
    return 1;
  }
}

function writeStoredStep(next: number): void {
  if (typeof window === 'undefined' || typeof window.sessionStorage === 'undefined') {
    return;
  }
  try {
    window.sessionStorage.setItem(STEP_STORAGE_KEY, String(next));
  } catch {
    /* Storage can be blocked in private contexts. */
  }
}

function markOnboardingCompleted(): void {
  if (typeof window === 'undefined' || typeof window.localStorage === 'undefined') {
    return;
  }
  try {
    window.localStorage.setItem(COMPLETED_STORAGE_KEY, 'true');
  } catch {
    /* Storage can be blocked in private contexts. */
  }
}

const currentStep = ref<number>(readStoredStep());
const profileSaved = ref(false);
const appearanceSaved = ref(false);
const projectSaved = ref(false);
const inviteSaved = ref(false);

function goToStep(step: number): void {
  const clamped = Math.min(TOTAL_STEPS, Math.max(1, step));
  currentStep.value = clamped;
  writeStoredStep(clamped);
}

const initialLocale = props.availableLocales.includes(shell.value.locale.locale)
  ? shell.value.locale.locale
  : (props.availableLocales[0] ?? shell.value.locale.locale);

const initialTimezone = props.availableTimezones.includes(shell.value.locale.timezone)
  ? shell.value.locale.timezone
  : (props.availableTimezones[0] ?? shell.value.locale.timezone);

const profileForm = useForm({
  name: props.user.name,
  email: props.user.email,
});

const selectedLocale = ref(initialLocale);
const selectedTimezone = ref(initialTimezone);

const orgForm = useForm({
  name: '',
  slug: '',
});

const appearanceForm = useForm({
  theme: theme.value,
  themePreset: (isThemePreset(preset.value) ? preset.value : 'default') as ThemePreset,
  locale: initialLocale,
  timezone: initialTimezone,
});

const projectForm = useForm({
  name: '',
  description: '',
});

const inviteForm = useForm({
  email: '',
  role: 'member',
});

const selectClass =
  'flex min-h-10 w-full rounded-md border border-input bg-background px-3 py-2 text-base text-foreground shadow-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-destructive md:text-sm';

const steps = computed<{ id: number; title: string; description: string; icon: Component }[]>(() => [
  {
    id: 1,
    title: t('onboarding.steps.profileTitle'),
    description: t('onboarding.steps.profileDescription'),
    icon: UserRound,
  },
  {
    id: 2,
    title: t('onboarding.steps.workspaceTitle'),
    description: t('onboarding.steps.workspaceDescription'),
    icon: Building2,
  },
  {
    id: 3,
    title: t('onboarding.steps.appearanceTitle'),
    description: t('onboarding.steps.appearanceDescription'),
    icon: Palette,
  },
  {
    id: 4,
    title: t('onboarding.steps.projectTitle'),
    description: t('onboarding.steps.projectDescription'),
    icon: FolderPlus,
  },
]);

const activeStepMeta = computed(() => steps.value[currentStep.value - 1] ?? steps.value[0]!);

const orgCount = computed(() =>
  Math.max(
    props.hasOrganization ? 1 : 0,
    accounts.value.filter((account) => account.kind === 'organization').length,
  ),
);

const themeOptions = computed<{ value: ThemePreference; label: string; icon: Component }[]>(() => [
  { value: 'light', label: t('common.theme.light'), icon: Sun },
  { value: 'dark', label: t('common.theme.dark'), icon: Moon },
  { value: 'system', label: t('common.theme.system'), icon: Monitor },
]);

const inviteRoleOptions = computed<SelectOption[]>(() => [
  { value: 'admin', label: t('org.role.admin') },
  { value: 'member', label: t('org.role.member') },
]);

function localeLabel(code: string): string {
  try {
    const displayNames = new Intl.DisplayNames([code], { type: 'language' });
    const label = displayNames.of(code);
    if (label) {
      return label.charAt(0).toUpperCase() + label.slice(1);
    }
  } catch {
    /* Fall back to raw locale tag. */
  }
  return code;
}

function swatchesFor(entry: ThemePresetMeta) {
  return resolvedTheme.value === 'dark' ? entry.dark : entry.light;
}

function chooseTheme(value: unknown): void {
  if (value === 'light' || value === 'dark' || value === 'system') {
    appearanceForm.theme = value;
    setTheme(value);
  }
}

function choosePreset(value: unknown): void {
  if (typeof value === 'string' && isThemePreset(value)) {
    appearanceForm.themePreset = value;
    setPreset(value);
  }
}

function saveProfileAndContinue(): void {
  profileSaved.value = false;
  appearanceForm.locale = selectedLocale.value;
  appearanceForm.timezone = selectedTimezone.value;
  profileForm.post('/settings/profile', {
    preserveScroll: true,
    preserveState: true,
    onSuccess: () => {
      profileSaved.value = true;
      goToStep(2);
    },
  });
}

function createOrganization(): void {
  orgForm.post('/organizations', {
    preserveScroll: true,
    preserveState: true,
    onSuccess: () => {
      orgForm.reset();
      goToStep(3);
    },
  });
}

function saveAppearanceAndContinue(): void {
  appearanceSaved.value = false;
  appearanceForm.theme = theme.value;
  appearanceForm.themePreset = isThemePreset(preset.value) ? preset.value : 'default';
  appearanceForm.locale = selectedLocale.value;
  appearanceForm.timezone = selectedTimezone.value;
  setTheme(appearanceForm.theme);
  setPreset(appearanceForm.themePreset);
  appearanceForm.post('/settings/appearance', {
    preserveScroll: true,
    preserveState: true,
    onSuccess: () => {
      appearanceSaved.value = true;
      goToStep(4);
    },
  });
}

function createProject(): void {
  projectSaved.value = false;
  projectForm.post('/projects', {
    preserveScroll: true,
    preserveState: true,
    onSuccess: () => {
      projectSaved.value = true;
      projectForm.reset();
    },
  });
}

function sendInvite(): void {
  inviteSaved.value = false;
  inviteForm.post('/organizations/invitations', {
    preserveScroll: true,
    preserveState: true,
    onSuccess: () => {
      inviteSaved.value = true;
      inviteForm.reset('email');
    },
  });
}

function finishOnboarding(): void {
  markOnboardingCompleted();
  writeStoredStep(1);
  router.visit('/dashboard');
}
</script>

<template>
  <AppLayout>
    <Head :title="t('onboarding.title')" />

    <div class="mx-auto grid w-full max-w-3xl gap-6">
      <header class="grid gap-2">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h1 class="text-2xl font-semibold tracking-tight text-foreground">
            {{ t('onboarding.title') }}
          </h1>
          <Badge variant="secondary" class="tabular-nums">
            {{ t('onboarding.stepOf', { current: currentStep, total: TOTAL_STEPS }) }}
          </Badge>
        </div>
        <p class="text-sm text-muted-foreground">{{ t('onboarding.description') }}</p>
      </header>

      <nav :aria-label="t('onboarding.title')">
        <ol class="grid grid-cols-2 gap-2 sm:grid-cols-4">
          <li v-for="step in steps" :key="step.id">
            <button
              type="button"
              :aria-current="currentStep === step.id ? 'step' : undefined"
              :class="[
                'flex min-h-12 w-full items-center gap-2 rounded-lg border px-3 py-2 text-start text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                currentStep === step.id
                  ? 'border-primary bg-primary/10 text-foreground'
                  : currentStep > step.id
                    ? 'border-success/40 bg-card text-foreground hover:bg-accent/40'
                    : 'border-border bg-card text-muted-foreground hover:bg-accent/40',
              ]"
              @click="goToStep(step.id)"
            >
              <span
                :class="[
                  'flex size-6 shrink-0 items-center justify-center rounded-full text-[11px] font-semibold tabular-nums',
                  currentStep === step.id
                    ? 'bg-primary text-primary-foreground'
                    : currentStep > step.id
                      ? 'bg-success text-success-foreground'
                      : 'bg-muted text-muted-foreground',
                ]"
                aria-hidden="true"
              >
                <Check v-if="currentStep > step.id" class="size-3.5" />
                <span v-else>{{ step.id }}</span>
              </span>
              <span class="truncate">{{ step.title }}</span>
            </button>
          </li>
        </ol>
      </nav>

      <Card>
        <CardHeader>
          <div class="flex items-center gap-2">
            <span
              class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
              aria-hidden="true"
            >
              <component :is="activeStepMeta.icon" class="size-4" />
            </span>
            <div class="grid gap-0.5">
              <CardTitle as="h2" class="text-lg">{{ activeStepMeta.title }}</CardTitle>
              <CardDescription>{{ activeStepMeta.description }}</CardDescription>
            </div>
          </div>
        </CardHeader>

        <!-- Step 1: Profile & Locale -->
        <template v-if="currentStep === 1">
          <form novalidate @submit.prevent="saveProfileAndContinue">
            <CardContent class="grid gap-4">
              <Alert v-if="profileSaved" variant="success" role="status" aria-live="polite">
                <CircleCheck class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
                <AlertDescription>{{ t('onboarding.profile.saved') }}</AlertDescription>
              </Alert>

              <div class="grid gap-1.5">
                <Label for="onboarding-name">{{ t('onboarding.profile.nameLabel') }}</Label>
                <Input
                  id="onboarding-name"
                  v-model="profileForm.name"
                  type="text"
                  autocomplete="name"
                  required
                  :aria-invalid="profileForm.errors.name ? 'true' : undefined"
                  :aria-describedby="profileForm.errors.name ? 'onboarding-name-error' : undefined"
                />
                <p
                  v-if="profileForm.errors.name"
                  id="onboarding-name-error"
                  role="alert"
                  class="text-xs font-medium text-destructive"
                >
                  {{ profileForm.errors.name }}
                </p>
              </div>

              <div class="grid gap-1.5">
                <Label for="onboarding-email">{{ t('onboarding.profile.emailLabel') }}</Label>
                <Input
                  id="onboarding-email"
                  v-model="profileForm.email"
                  type="email"
                  disabled
                />
              </div>

              <div class="grid gap-4 sm:grid-cols-2">
                <div class="grid gap-1.5">
                  <Label for="onboarding-locale">{{ t('onboarding.profile.localeLabel') }}</Label>
                  <select
                    id="onboarding-locale"
                    v-model="selectedLocale"
                    :class="selectClass"
                  >
                    <option v-for="code in props.availableLocales" :key="code" :value="code">
                      {{ localeLabel(code) }}
                    </option>
                  </select>
                </div>

                <div class="grid gap-1.5">
                  <Label for="onboarding-timezone">{{ t('onboarding.profile.timezoneLabel') }}</Label>
                  <select
                    id="onboarding-timezone"
                    v-model="selectedTimezone"
                    :class="selectClass"
                  >
                    <option v-for="zone in props.availableTimezones" :key="zone" :value="zone">
                      {{ zone }}
                    </option>
                  </select>
                </div>
              </div>
            </CardContent>

            <CardFooter class="flex flex-wrap items-center justify-between gap-2 pt-2">
              <Button type="button" variant="ghost" @click="goToStep(2)">
                {{ t('onboarding.skip') }}
              </Button>
              <Button type="submit" :disabled="profileForm.processing">
                <Loader2
                  v-if="profileForm.processing"
                  class="size-4 shrink-0 animate-spin"
                  aria-hidden="true"
                />
                {{ t('onboarding.saveAndContinue') }}
                <ArrowRight class="size-4 shrink-0" aria-hidden="true" />
              </Button>
            </CardFooter>
          </form>
        </template>

        <!-- Step 2: Workspace -->
        <template v-else-if="currentStep === 2">
          <CardContent class="grid gap-4">
            <Alert v-if="props.hasOrganization" variant="info" role="status">
              <AlertDescription>
                {{ t('onboarding.workspace.hasOrgNotice', { count: orgCount }) }}
              </AlertDescription>
            </Alert>

            <form
              v-if="props.canCreateOrganization"
              class="grid gap-4"
              novalidate
              @submit.prevent="createOrganization"
            >
              <div class="grid gap-1.5">
                <Label for="onboarding-org-name">{{ t('onboarding.workspace.orgNameLabel') }}</Label>
                <Input
                  id="onboarding-org-name"
                  v-model="orgForm.name"
                  type="text"
                  :placeholder="t('onboarding.workspace.orgNamePlaceholder')"
                  :aria-invalid="orgForm.errors.name ? 'true' : undefined"
                  :aria-describedby="orgForm.errors.name ? 'onboarding-org-name-error' : undefined"
                />
                <p
                  v-if="orgForm.errors.name"
                  id="onboarding-org-name-error"
                  role="alert"
                  class="text-xs font-medium text-destructive"
                >
                  {{ orgForm.errors.name }}
                </p>
              </div>

              <div class="grid gap-1.5">
                <Label for="onboarding-org-slug">{{ t('onboarding.workspace.orgSlugLabel') }}</Label>
                <Input
                  id="onboarding-org-slug"
                  v-model="orgForm.slug"
                  type="text"
                  :placeholder="t('onboarding.workspace.orgSlugPlaceholder')"
                  :aria-invalid="orgForm.errors.slug ? 'true' : undefined"
                  :aria-describedby="orgForm.errors.slug ? 'onboarding-org-slug-error' : undefined"
                />
                <p
                  v-if="orgForm.errors.slug"
                  id="onboarding-org-slug-error"
                  role="alert"
                  class="text-xs font-medium text-destructive"
                >
                  {{ orgForm.errors.slug }}
                </p>
              </div>

              <div>
                <Button type="submit" :disabled="orgForm.processing || orgForm.name.trim() === ''">
                  <Loader2
                    v-if="orgForm.processing"
                    class="size-4 shrink-0 animate-spin"
                    aria-hidden="true"
                  />
                  <Building2 v-else class="size-4 shrink-0" aria-hidden="true" />
                  {{ t('onboarding.workspace.createOrg') }}
                </Button>
              </div>
            </form>

            <div v-else class="grid gap-2 rounded-lg border border-border bg-muted/30 p-4 text-sm text-muted-foreground">
              <p>{{ t('onboarding.workspace.personalHint') }}</p>
              <p class="text-xs">{{ t('onboarding.workspace.skipHint') }}</p>
            </div>

            <p v-if="props.canCreateOrganization" class="text-xs text-muted-foreground">
              {{ t('onboarding.workspace.skipHint') }}
            </p>
          </CardContent>

          <CardFooter class="flex flex-wrap items-center justify-between gap-2 pt-2">
            <Button type="button" variant="outline" @click="goToStep(1)">
              <ArrowLeft class="size-4 shrink-0" aria-hidden="true" />
              {{ t('onboarding.back') }}
            </Button>
            <div class="flex flex-wrap items-center gap-2">
              <Button type="button" variant="ghost" @click="goToStep(3)">
                {{ t('onboarding.skip') }}
              </Button>
              <Button type="button" @click="goToStep(3)">
                {{ t('onboarding.next') }}
                <ArrowRight class="size-4 shrink-0" aria-hidden="true" />
              </Button>
            </div>
          </CardFooter>
        </template>

        <!-- Step 3: Appearance & Theme -->
        <template v-else-if="currentStep === 3">
          <form novalidate @submit.prevent="saveAppearanceAndContinue">
            <CardContent class="grid gap-5">
              <Alert v-if="appearanceSaved" variant="success" role="status" aria-live="polite">
                <CircleCheck class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
                <AlertDescription>{{ t('onboarding.appearance.saved') }}</AlertDescription>
              </Alert>

              <div class="grid gap-2">
                <p class="text-sm font-medium text-foreground">
                  {{ t('onboarding.appearance.modeLabel') }}
                </p>
                <RadioGroupRoot
                  :model-value="theme"
                  :aria-label="t('onboarding.appearance.modeLabel')"
                  class="grid gap-2 sm:grid-cols-3"
                  @update:model-value="chooseTheme"
                >
                  <RadioGroupItem
                    v-for="option in themeOptions"
                    :key="option.value"
                    :value="option.value"
                    :class="[
                      'inline-flex min-h-10 items-center gap-2 rounded-md border px-3 py-2 text-start text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                      theme === option.value
                        ? 'border-primary bg-primary/10 text-foreground'
                        : 'border-input bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
                    ]"
                  >
                    <component :is="option.icon" class="size-4 shrink-0" aria-hidden="true" />
                    <span>{{ option.label }}</span>
                    <Check
                      v-if="theme === option.value"
                      class="ms-auto size-4 shrink-0"
                      aria-hidden="true"
                    />
                  </RadioGroupItem>
                </RadioGroupRoot>
              </div>

              <div class="grid gap-2">
                <p class="text-sm font-medium text-foreground">
                  {{ t('onboarding.appearance.presetLabel') }}
                </p>
                <RadioGroupRoot
                  :model-value="preset"
                  :aria-label="t('onboarding.appearance.presetLabel')"
                  class="grid grid-cols-2 gap-2.5 sm:grid-cols-5"
                  @update:model-value="choosePreset"
                >
                  <RadioGroupItem
                    v-for="entry in presets"
                    :key="entry.id"
                    :value="entry.id"
                    :aria-label="t(entry.labelKey)"
                    :class="[
                      'relative flex min-h-16 flex-col justify-between gap-2 rounded-xl border p-2.5 text-start transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                      preset === entry.id
                        ? 'border-primary ring-1 ring-primary'
                        : 'border-border hover:border-input',
                    ]"
                  >
                    <div class="flex items-center gap-1" aria-hidden="true">
                      <span
                        class="size-4 rounded-full border border-border/50"
                        :style="{ backgroundColor: swatchesFor(entry).primary }"
                      />
                      <span
                        class="size-4 rounded-full border border-border/50"
                        :style="{ backgroundColor: swatchesFor(entry).sidebar }"
                      />
                      <span
                        class="size-4 rounded-full border border-border/50"
                        :style="{ backgroundColor: swatchesFor(entry).background }"
                      />
                    </div>
                    <span class="text-xs font-semibold text-foreground">
                      {{ t(entry.labelKey) }}
                    </span>
                    <span
                      v-if="preset === entry.id"
                      class="absolute end-2 top-2 flex size-4 items-center justify-center rounded-full bg-primary text-primary-foreground"
                      aria-hidden="true"
                    >
                      <Check class="size-2.5" />
                    </span>
                  </RadioGroupItem>
                </RadioGroupRoot>
              </div>
            </CardContent>

            <CardFooter class="flex flex-wrap items-center justify-between gap-2 pt-2">
              <Button type="button" variant="outline" @click="goToStep(2)">
                <ArrowLeft class="size-4 shrink-0" aria-hidden="true" />
                {{ t('onboarding.back') }}
              </Button>
              <div class="flex flex-wrap items-center gap-2">
                <Button type="button" variant="ghost" @click="goToStep(4)">
                  {{ t('onboarding.skip') }}
                </Button>
                <Button type="submit" :disabled="appearanceForm.processing">
                  <Loader2
                    v-if="appearanceForm.processing"
                    class="size-4 shrink-0 animate-spin"
                    aria-hidden="true"
                  />
                  {{ t('onboarding.appearance.saveAppearance') }}
                  <ArrowRight class="size-4 shrink-0" aria-hidden="true" />
                </Button>
              </div>
            </CardFooter>
          </form>
        </template>

        <!-- Step 4: First Project & Invite -->
        <template v-else>
          <CardContent class="grid gap-6">
            <Alert v-if="props.projectsCount > 0" variant="info" role="status">
              <AlertDescription>
                {{ t('onboarding.project.projectCountHint', { count: props.projectsCount }) }}
              </AlertDescription>
            </Alert>

            <Alert v-if="projectSaved" variant="success" role="status" aria-live="polite">
              <CircleCheck class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
              <AlertDescription>{{ t('onboarding.project.projectCreated') }}</AlertDescription>
            </Alert>

            <form
              v-if="props.canCreateProjects"
              class="grid gap-4"
              novalidate
              @submit.prevent="createProject"
            >
              <div class="grid gap-1.5">
                <Label for="onboarding-project-name">
                  {{ t('onboarding.project.projectNameLabel') }}
                </Label>
                <Input
                  id="onboarding-project-name"
                  v-model="projectForm.name"
                  type="text"
                  :placeholder="t('onboarding.project.projectNamePlaceholder')"
                  :aria-invalid="projectForm.errors.name ? 'true' : undefined"
                  :aria-describedby="
                    projectForm.errors.name ? 'onboarding-project-name-error' : undefined
                  "
                />
                <p
                  v-if="projectForm.errors.name"
                  id="onboarding-project-name-error"
                  role="alert"
                  class="text-xs font-medium text-destructive"
                >
                  {{ projectForm.errors.name }}
                </p>
              </div>

              <div class="grid gap-1.5">
                <Label for="onboarding-project-desc">
                  {{ t('onboarding.project.projectDescLabel') }}
                </Label>
                <Input
                  id="onboarding-project-desc"
                  v-model="projectForm.description"
                  type="text"
                  :placeholder="t('onboarding.project.projectDescPlaceholder')"
                />
              </div>

              <div>
                <Button
                  type="submit"
                  :disabled="projectForm.processing || projectForm.name.trim() === ''"
                >
                  <Loader2
                    v-if="projectForm.processing"
                    class="size-4 shrink-0 animate-spin"
                    aria-hidden="true"
                  />
                  <FolderPlus v-else class="size-4 shrink-0" aria-hidden="true" />
                  {{ t('onboarding.project.createProject') }}
                </Button>
              </div>
            </form>

            <div class="grid gap-3 border-t border-border pt-5">
              <div class="flex items-center gap-2">
                <Mail class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                <h3 class="text-sm font-semibold text-foreground">
                  {{ t('onboarding.project.inviteTitle') }}
                </h3>
              </div>

              <Alert v-if="inviteSaved" variant="success" role="status" aria-live="polite">
                <AlertDescription>{{ t('onboarding.project.inviteSent') }}</AlertDescription>
              </Alert>

              <form
                v-if="props.canInviteMembers"
                class="grid gap-3 sm:grid-cols-[1fr_10rem_auto] sm:items-end"
                novalidate
                @submit.prevent="sendInvite"
              >
                <div class="grid gap-1.5">
                  <Label for="onboarding-invite-email">
                    {{ t('onboarding.project.inviteEmailLabel') }}
                  </Label>
                  <Input
                    id="onboarding-invite-email"
                    v-model="inviteForm.email"
                    type="email"
                    inputmode="email"
                    :aria-invalid="inviteForm.errors.email ? 'true' : undefined"
                    :aria-describedby="
                      inviteForm.errors.email ? 'onboarding-invite-email-error' : undefined
                    "
                  />
                  <p
                    v-if="inviteForm.errors.email"
                    id="onboarding-invite-email-error"
                    role="alert"
                    class="text-xs font-medium text-destructive"
                  >
                    {{ inviteForm.errors.email }}
                  </p>
                </div>

                <div class="grid gap-1.5">
                  <Label for="onboarding-invite-role">
                    {{ t('onboarding.project.inviteRoleLabel') }}
                  </Label>
                  <Select
                    id="onboarding-invite-role"
                    v-model="inviteForm.role"
                    :options="inviteRoleOptions"
                  />
                </div>

                <Button
                  type="submit"
                  variant="outline"
                  :disabled="inviteForm.processing || inviteForm.email.trim() === ''"
                >
                  <Loader2
                    v-if="inviteForm.processing"
                    class="size-4 shrink-0 animate-spin"
                    aria-hidden="true"
                  />
                  {{ t('onboarding.project.sendInvite') }}
                </Button>
              </form>

              <p
                v-else
                class="rounded-lg border border-dashed border-border px-3 py-2.5 text-xs text-muted-foreground"
              >
                {{ t('onboarding.project.inviteDisabledHint') }}
              </p>
            </div>
          </CardContent>

          <CardFooter class="flex flex-wrap items-center justify-between gap-2 pt-2">
            <Button type="button" variant="outline" @click="goToStep(3)">
              <ArrowLeft class="size-4 shrink-0" aria-hidden="true" />
              {{ t('onboarding.back') }}
            </Button>
            <Button type="button" @click="finishOnboarding">
              <Check class="size-4 shrink-0" aria-hidden="true" />
              {{ t('onboarding.finish') }}
            </Button>
          </CardFooter>
        </template>
      </Card>
    </div>
  </AppLayout>
</template>

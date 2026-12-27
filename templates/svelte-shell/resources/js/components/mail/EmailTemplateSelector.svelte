<script lang="ts">
  import { LoaderCircle, Mail, RotateCcw, Save, Send } from '@lucide/svelte';
  import Badge from '@/components/ui/Badge.svelte';
  import Button from '@/components/ui/Button.svelte';
  import Label from '@/components/ui/Label.svelte';
  import Switch from '@/components/ui/Switch.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import type { TemplateSelectorItem, TemplateStatusKind } from './types';

  interface Props {
    templates: TemplateSelectorItem[];
    selectedKey: string;
    supportedLocales: string[];
    selectedLocale: string;
    enabled: boolean;
    canManage: boolean;
    dirty: boolean;
    saving: boolean;
    activeDriverLabel: string;
    onSelectKey: (key: string) => void;
    onSelectLocale: (locale: string) => void;
    onUpdateEnabled: (value: boolean) => void;
    onDiscard: () => void;
    onSave: () => void;
    onOpenTest: () => void;
  }

  let {
    templates,
    selectedKey,
    supportedLocales,
    selectedLocale,
    enabled,
    canManage,
    dirty,
    saving,
    activeDriverLabel,
    onSelectKey,
    onSelectLocale,
    onUpdateEnabled,
    onDiscard,
    onSave,
    onOpenTest,
  }: Props = $props();

  const i18n = useI18n();
  const t = i18n.t;

  function statusDotClass(status: TemplateStatusKind): string {
    switch (status) {
      case 'custom':
        return 'bg-info';
      case 'disabled':
        return 'bg-warning';
      case 'default':
      default:
        return 'bg-muted-foreground/50';
    }
  }

  function formatLocaleLabel(loc: string): string {
    if (loc.toLowerCase() === 'en') {
      return 'EN';
    }
    if (loc.toLowerCase() === 'pt-br') {
      return 'PT-BR';
    }
    return loc.toUpperCase();
  }
</script>

<header class="rounded-xl border border-border bg-card shadow-[var(--shadow-card)]">
  <!-- Primary Command Row -->
  <div
    class="flex flex-col gap-3 border-b border-border px-4 py-3 lg:flex-row lg:items-center lg:justify-between"
  >
    <div class="flex min-w-0 flex-wrap items-center gap-2.5">
      <div class="flex items-center gap-2">
        <Mail class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <h1 class="text-base font-semibold tracking-tight text-foreground sm:text-lg">
          {t('admin.mail.title')}
        </h1>
      </div>

      <Badge variant="outline" class="px-2 py-0.5 text-[11px] font-medium text-muted-foreground">
        {t('admin.mail.activeDriverLabel')}: {activeDriverLabel}
      </Badge>

      {#if dirty}
        <Badge
          variant="warning"
          role="status"
          class="gap-1.5 px-2 py-0.5 text-[11px] font-medium"
        >
          <span class="size-1.5 rounded-full bg-current" aria-hidden="true"></span>
          {t('admin.mail.studio.dirtyBadge')}
        </Badge>
      {:else}
        <Badge
          variant="secondary"
          role="status"
          class="px-2 py-0.5 text-[11px] font-medium text-muted-foreground"
        >
          {t('admin.mail.studio.savedBadge')}
        </Badge>
      {/if}
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <div
        class="flex items-center gap-2 rounded-lg border border-border bg-background px-2.5 py-0.5"
        title={t('admin.mail.enabledHint')}
      >
        <Label
          for="mail-studio-enabled"
          class="cursor-pointer whitespace-nowrap text-xs font-medium text-foreground"
        >
          {enabled
            ? t('admin.mail.studio.enabledShort')
            : t('admin.mail.studio.enabledDisabledShort')}
        </Label>
        <Switch
          id="mail-studio-enabled"
          checked={enabled}
          disabled={!canManage}
          ariaLabel={t('admin.mail.enabledLabel')}
          onCheckedChange={onUpdateEnabled}
        />
      </div>

      {#if canManage}
        <Button
          variant="outline"
          size="sm"
          class="min-h-9"
          disabled={!dirty || saving}
          title={t('admin.mail.studio.discardHint')}
          onclick={onDiscard}
        >
          <RotateCcw class="size-3.5" aria-hidden="true" />
          {t('admin.mail.studio.discardButton')}
        </Button>

        <Button
          variant="outline"
          size="sm"
          class="min-h-9"
          onclick={onOpenTest}
        >
          <Send class="size-3.5" aria-hidden="true" />
          {t('admin.mail.studio.openTestButton')}
        </Button>

        <Button
          size="sm"
          class="min-h-9"
          disabled={saving}
          title={t('admin.mail.studio.saveShortcutHint')}
          onclick={onSave}
        >
          {#if saving}
            <LoaderCircle class="size-3.5 animate-spin" aria-hidden="true" />
          {:else}
            <Save class="size-3.5" aria-hidden="true" />
          {/if}
          {saving ? t('admin.mail.saving') : t('admin.mail.save')}
        </Button>
      {/if}
    </div>
  </div>

  <!-- Template & Locale Switcher Row -->
  <div class="flex flex-col gap-3 px-4 py-2.5 lg:flex-row lg:items-center lg:justify-between">
    <div
      role="group"
      aria-label={t('admin.mail.studio.templatesAria')}
      class="flex min-w-0 flex-wrap items-center gap-1.5 px-0.5 py-0.5 lg:flex-nowrap lg:overflow-x-auto"
    >
      {#each templates as item (item.key)}
        {const isSelected = $derived(selectedKey === item.key)}
        <button
          type="button"
          aria-pressed={isSelected}
          title="{item.label} — {item.statusLabel}"
          class="inline-flex min-h-9 shrink-0 items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background {isSelected
            ? 'border-primary/40 bg-primary/10 text-foreground shadow-sm'
            : 'border-transparent bg-muted/60 text-muted-foreground hover:border-border hover:bg-accent/60 hover:text-foreground'}"
          onclick={() => onSelectKey(item.key)}
        >
          <span
            class="size-2 shrink-0 rounded-full {statusDotClass(item.status)}"
            aria-hidden="true"
          ></span>
          <span class="whitespace-nowrap">{item.label}</span>
          <span class="sr-only">({item.statusLabel})</span>
        </button>
      {/each}
    </div>

    <div class="flex shrink-0 flex-wrap items-center gap-3">
      <!-- Status dot legend -->
      <div
        class="hidden items-center gap-3 text-[11px] text-muted-foreground 2xl:flex"
        aria-hidden="true"
      >
        <span class="inline-flex items-center gap-1.5">
          <span class="size-1.5 rounded-full bg-info"></span>
          {t('admin.mail.studio.statusCustom')}
        </span>
        <span class="inline-flex items-center gap-1.5">
          <span class="size-1.5 rounded-full bg-muted-foreground/50"></span>
          {t('admin.mail.studio.statusDefault')}
        </span>
        <span class="inline-flex items-center gap-1.5">
          <span class="size-1.5 rounded-full bg-warning"></span>
          {t('admin.mail.studio.statusDisabled')}
        </span>
      </div>

      <!-- Locale Segmented Toggle -->
      <div
        role="group"
        aria-label={t('admin.mail.localeLabel')}
        class="inline-flex items-center gap-0.5 rounded-lg bg-muted p-0.5"
      >
        {#each supportedLocales as loc (loc)}
          {const isSelected = $derived(selectedLocale === loc)}
          <button
            type="button"
            aria-pressed={isSelected}
            class="inline-flex min-h-8 items-center justify-center rounded-md px-2.5 py-1 text-xs font-semibold tracking-wide transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background {isSelected
              ? 'bg-background text-foreground shadow-sm'
              : 'text-muted-foreground hover:text-foreground'}"
            onclick={() => onSelectLocale(loc)}
          >
            {formatLocaleLabel(loc)}
          </button>
        {/each}
      </div>
    </div>
  </div>
</header>

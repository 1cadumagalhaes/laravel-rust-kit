import { Loader2, Mail, RotateCcw, Save, Send } from 'lucide-react';
import { Badge, Button, Label, Switch } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { cn } from '@/lib/utils';
import type { TemplateSelectorItem, TemplateStatusKind } from './types';

export interface EmailTemplateSelectorProps {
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
  onEnabledChange: (value: boolean) => void;
  onDiscard: () => void;
  onSave: () => void;
  onOpenTest: () => void;
}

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

export function EmailTemplateSelector({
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
  onEnabledChange,
  onDiscard,
  onSave,
  onOpenTest,
}: EmailTemplateSelectorProps) {
  const { t } = useI18n();

  return (
    <header className="rounded-xl border border-border bg-card shadow-[var(--shadow-card)]">
      {/* Primary Command Row */}
      <div className="flex flex-col gap-3 border-b border-border px-4 py-3 lg:flex-row lg:items-center lg:justify-between">
        <div className="flex min-w-0 flex-wrap items-center gap-2.5">
          <div className="flex items-center gap-2">
            <Mail className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            <h1 className="text-base font-semibold tracking-tight text-foreground sm:text-lg">
              {t('admin.mail.title')}
            </h1>
          </div>

          <Badge
            variant="outline"
            className="px-2 py-0.5 text-[11px] font-medium text-muted-foreground"
          >
            {t('admin.mail.activeDriver')}: {activeDriverLabel}
          </Badge>

          {dirty ? (
            <Badge
              variant="warning"
              role="status"
              className="gap-1.5 px-2 py-0.5 text-[11px] font-medium"
            >
              <span className="size-1.5 rounded-full bg-current" aria-hidden="true" />
              {t('admin.mail.studio.dirtyBadge')}
            </Badge>
          ) : (
            <Badge
              variant="secondary"
              role="status"
              className="px-2 py-0.5 text-[11px] font-medium text-muted-foreground"
            >
              {t('admin.mail.studio.savedBadge')}
            </Badge>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div
            className="flex items-center gap-2 rounded-lg border border-border bg-background px-2.5 py-0.5"
            title={t('admin.mail.enabledHint')}
          >
            <Label
              htmlFor="mail-studio-enabled"
              className="cursor-pointer whitespace-nowrap text-xs font-medium text-foreground"
            >
              {enabled
                ? t('admin.mail.studio.enabledShort')
                : t('admin.mail.studio.enabledDisabledShort')}
            </Label>
            <Switch
              id="mail-studio-enabled"
              checked={enabled}
              disabled={!canManage}
              aria-label={t('admin.mail.enabledLabel')}
              onCheckedChange={onEnabledChange}
            />
          </div>

          {canManage ? (
            <>
              <Button
                variant="outline"
                size="sm"
                className="min-h-9"
                disabled={!dirty || saving}
                title={t('admin.mail.studio.discardHint')}
                onClick={onDiscard}
              >
                <RotateCcw className="size-3.5" aria-hidden="true" />
                {t('admin.mail.studio.discardButton')}
              </Button>

              <Button variant="outline" size="sm" className="min-h-9" onClick={onOpenTest}>
                <Send className="size-3.5" aria-hidden="true" />
                {t('admin.mail.studio.openTestButton')}
              </Button>

              <Button
                size="sm"
                className="min-h-9"
                disabled={saving}
                title={t('admin.mail.studio.saveShortcutHint')}
                onClick={onSave}
              >
                {saving ? (
                  <Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
                ) : (
                  <Save className="size-3.5" aria-hidden="true" />
                )}
                {saving ? t('admin.mail.saving') : t('admin.mail.saveAction')}
              </Button>
            </>
          ) : null}
        </div>
      </div>

      {/* Template & Locale Switcher Row */}
      <div className="flex flex-col gap-3 px-4 py-2.5 lg:flex-row lg:items-center lg:justify-between">
        <div
          role="group"
          aria-label={t('admin.mail.studio.templatesAria')}
          className="flex min-w-0 flex-wrap items-center gap-1.5 px-0.5 py-0.5 lg:flex-nowrap lg:overflow-x-auto"
        >
          {templates.map((item) => {
            const active = selectedKey === item.key;
            return (
              <button
                key={item.key}
                type="button"
                aria-pressed={active}
                title={`${item.label} — ${item.statusLabel}`}
                className={cn(
                  'inline-flex min-h-9 shrink-0 items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                  active
                    ? 'border-primary/40 bg-primary/10 text-foreground shadow-sm'
                    : 'border-transparent bg-muted/60 text-muted-foreground hover:border-border hover:bg-accent/60 hover:text-foreground',
                )}
                onClick={() => onSelectKey(item.key)}
              >
                <span
                  className={cn('size-2 shrink-0 rounded-full', statusDotClass(item.status))}
                  aria-hidden="true"
                />
                <span className="whitespace-nowrap">{item.label}</span>
                <span className="sr-only">({item.statusLabel})</span>
              </button>
            );
          })}
        </div>

        <div className="flex shrink-0 flex-wrap items-center gap-3">
          {/* Status dot legend */}
          <div
            className="hidden items-center gap-3 text-[11px] text-muted-foreground 2xl:flex"
            aria-hidden="true"
          >
            <span className="inline-flex items-center gap-1.5">
              <span className="size-1.5 rounded-full bg-info" />
              {t('admin.mail.studio.statusCustom')}
            </span>
            <span className="inline-flex items-center gap-1.5">
              <span className="size-1.5 rounded-full bg-muted-foreground/50" />
              {t('admin.mail.studio.statusDefault')}
            </span>
            <span className="inline-flex items-center gap-1.5">
              <span className="size-1.5 rounded-full bg-warning" />
              {t('admin.mail.studio.statusDisabled')}
            </span>
          </div>

          {/* Locale Segmented Toggle */}
          <div
            role="group"
            aria-label={t('admin.mail.localeLabel')}
            className="inline-flex items-center gap-0.5 rounded-lg bg-muted p-0.5"
          >
            {supportedLocales.map((loc) => {
              const active = selectedLocale === loc;
              return (
                <button
                  key={loc}
                  type="button"
                  aria-pressed={active}
                  className={cn(
                    'inline-flex min-h-8 items-center justify-center rounded-md px-2.5 py-1 text-xs font-semibold tracking-wide transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background',
                    active
                      ? 'bg-background text-foreground shadow-sm'
                      : 'text-muted-foreground hover:text-foreground',
                  )}
                  onClick={() => onSelectLocale(loc)}
                >
                  {formatLocaleLabel(loc)}
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </header>
  );
}

export default EmailTemplateSelector;

import { useEffect, useState } from 'react';
import { CircleAlert, CircleCheck, Info, TriangleAlert, X, type LucideIcon } from 'lucide-react';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import { useShell } from '@/hooks/useShell';
import { cn } from '@/lib/utils';
import type { FlashLevel } from '@/types/generated';

interface FlashAppearance {
  icon: LucideIcon;
  variant: 'info' | 'success' | 'warning' | 'destructive';
  labelKey: string;
  iconClass: string;
}

const APPEARANCE: Record<FlashLevel, FlashAppearance> = {
  info: { icon: Info, variant: 'info', labelKey: 'flash.info', iconClass: 'text-info' },
  success: {
    icon: CircleCheck,
    variant: 'success',
    labelKey: 'flash.success',
    iconClass: 'text-success',
  },
  warning: {
    icon: TriangleAlert,
    variant: 'warning',
    labelKey: 'flash.warning',
    iconClass: 'text-warning',
  },
  error: {
    icon: CircleAlert,
    variant: 'destructive',
    labelKey: 'flash.error',
    iconClass: 'text-destructive',
  },
};

export interface FlashBannerProps {
  className?: string;
  onDismiss?: () => void;
}

export function FlashBanner({ className, onDismiss }: FlashBannerProps) {
  const { flash } = useShell();
  const { t } = useI18n();
  const [dismissedKey, setDismissedKey] = useState<string | null>(null);

  useEffect(() => {
    if (!flash) {
      setDismissedKey(null);
    }
  }, [flash]);

  let visible: {
    level: FlashLevel;
    message: string;
    key: string;
    appearance: FlashAppearance;
  } | null = null;
  if (flash) {
    const key = `${flash.level}:${flash.message}`;
    if (dismissedKey !== key) {
      visible = { ...flash, key, appearance: APPEARANCE[flash.level] };
    }
  }

  function dismiss(): void {
    if (visible) {
      setDismissedKey(visible.key);
    }
    onDismiss?.();
  }

  if (!visible) {
    return null;
  }

  const Icon = visible.appearance.icon;

  return (
    <div
      role={visible.level === 'error' ? 'alert' : 'status'}
      aria-live={visible.level === 'error' ? 'assertive' : 'polite'}
    >
      <Alert variant={visible.appearance.variant} className={cn('items-start', className)}>
        <Icon
          className={cn('mt-0.5 size-5 shrink-0', visible.appearance.iconClass)}
          aria-hidden="true"
        />
        <div className="grid flex-1 gap-1">
          <AlertTitle>{t(visible.appearance.labelKey)}</AlertTitle>
          <AlertDescription className="text-foreground/90">{visible.message}</AlertDescription>
        </div>
        <button
          type="button"
          className="-me-2 -mt-2 inline-flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          aria-label={t('app.dismiss')}
          onClick={dismiss}
        >
          <X className="size-4" aria-hidden="true" />
        </button>
      </Alert>
    </div>
  );
}

export default FlashBanner;

import { useState } from 'react';
import { Eye, EyeOff } from 'lucide-react';
import { useI18n } from '@/hooks/useI18n';
import { cn } from '@/lib/utils';
import { Input, type InputProps } from './Input';

export type PasswordInputProps = Omit<InputProps, 'type'>;

export function PasswordInput({
  className,
  disabled = false,
  ref,
  ...props
}: PasswordInputProps) {
  const { t } = useI18n();
  const [visible, setVisible] = useState(false);

  function toggleVisibility(): void {
    if (disabled) {
      return;
    }
    setVisible((current) => !current);
  }

  return (
    <div className="relative">
      <Input
        ref={ref}
        type={visible ? 'text' : 'password'}
        disabled={disabled}
        className={cn('pe-11', className)}
        {...props}
      />
      <button
        type="button"
        disabled={disabled}
        aria-label={visible ? t('validation.hidePassword') : t('validation.showPassword')}
        aria-pressed={visible}
        onClick={toggleVisibility}
        className="absolute inset-y-0 end-0 inline-flex min-h-10 min-w-10 items-center justify-center rounded-md text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50"
      >
        {visible ? (
          <EyeOff className="size-4" aria-hidden="true" />
        ) : (
          <Eye className="size-4" aria-hidden="true" />
        )}
      </button>
    </div>
  );
}

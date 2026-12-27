import { CheckCircle2, Info, Loader2, Mail, Send, TriangleAlert } from 'lucide-react';
import {
  Alert,
  AlertDescription,
  Badge,
  Button,
  Dialog,
  Input,
  Label,
} from '@/components/ui';
import { useI18n } from '@/hooks/useI18n';
import type { SendTestEmailResultDto } from '@/types/admin';

export interface EmailTestSendPanelProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  recipient: string;
  onRecipientChange: (value: string) => void;
  activeDriverLabel: string;
  templateLabel: string;
  selectedLocale: string;
  dirty: boolean;
  sending: boolean;
  testResult: SendTestEmailResultDto | null;
  testError: string;
  onSend: () => void;
}

export function EmailTestSendPanel({
  open,
  onOpenChange,
  recipient,
  onRecipientChange,
  activeDriverLabel,
  templateLabel,
  selectedLocale,
  dirty,
  sending,
  testResult,
  testError,
  onSend,
}: EmailTestSendPanelProps) {
  const { t } = useI18n();

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title={t('admin.mail.studio.testDialogTitle')}
      description={t('admin.mail.studio.testDialogDescription')}
      footer={
        <>
          <Button variant="outline" onClick={() => onOpenChange(false)}>
            {t('admin.mail.studio.testCancel')}
          </Button>
          <Button type="submit" form="mail-studio-test-form" disabled={sending}>
            {sending ? (
              <Loader2 className="size-4 animate-spin" aria-hidden="true" />
            ) : (
              <Send className="size-4" aria-hidden="true" />
            )}
            {sending ? t('admin.mail.testSending') : t('admin.mail.testSendAction')}
          </Button>
        </>
      }
    >
      <div className="grid gap-4">
        <div className="flex flex-wrap items-center gap-2">
          <Badge variant="outline" className="gap-1.5 px-2.5 py-1 text-xs font-medium">
            <Mail className="size-3.5 text-muted-foreground" aria-hidden="true" />
            {t('admin.mail.activeDriver')}: {activeDriverLabel}
          </Badge>
          <Badge variant="secondary" className="px-2.5 py-1 text-xs font-medium">
            {t('admin.mail.studio.testTemplateMeta', {
              template: templateLabel,
              locale: selectedLocale,
            })}
          </Badge>
        </div>

        {dirty ? (
          <Alert variant="info" role="status">
            <Info className="mt-0.5 size-4 shrink-0 text-info" aria-hidden="true" />
            <AlertDescription className="text-xs text-foreground/90">
              {t('admin.mail.studio.testDraftNotice')}
            </AlertDescription>
          </Alert>
        ) : null}

        {testError ? (
          <Alert id="mail-test-error" variant="destructive" role="alert">
            <TriangleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
            <AlertDescription className="text-foreground/90">{testError}</AlertDescription>
          </Alert>
        ) : null}

        {testResult ? (
          <Alert variant="success" role="status">
            <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
            <div className="grid gap-1">
              <AlertDescription className="text-foreground/90">
                {testResult.messageId && testResult.messageId.trim() !== ''
                  ? t('admin.mail.testSuccessWithId', {
                      to: testResult.to,
                      id: testResult.messageId,
                    })
                  : t('admin.mail.testSuccess', { to: testResult.to })}
              </AlertDescription>
            </div>
          </Alert>
        ) : null}

        <form
          id="mail-studio-test-form"
          className="grid gap-2"
          noValidate
          onSubmit={(event) => {
            event.preventDefault();
            onSend();
          }}
        >
          <Label htmlFor="mail-test-to">{t('admin.mail.testRecipientLabel')}</Label>
          <Input
            id="mail-test-to"
            value={recipient}
            onChange={(event) => onRecipientChange(event.target.value)}
            type="email"
            inputMode="email"
            name="to"
            placeholder={t('admin.mail.testRecipientPlaceholder')}
            autoComplete="email"
            aria-invalid={testError ? 'true' : undefined}
            aria-describedby={testError ? 'mail-test-error' : undefined}
          />
        </form>
      </div>
    </Dialog>
  );
}

export default EmailTestSendPanel;

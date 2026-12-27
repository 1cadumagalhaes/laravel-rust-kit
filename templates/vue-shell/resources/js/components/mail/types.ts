export type StudioActiveField = 'subject' | 'body';
export type StudioPane = 'composer' | 'preview';
export type PreviewViewport = 'desktop' | 'mobile';
export type PreviewMode = 'visual' | 'text' | 'source';
export type PreviewStatus = 'idle' | 'loading' | 'live' | 'error';
export type TemplateStatusKind = 'custom' | 'default' | 'disabled';

export type ToolbarAction =
  | 'h1'
  | 'h2'
  | 'bold'
  | 'italic'
  | 'code'
  | 'list'
  | 'quote'
  | 'divider'
  | 'link'
  | 'button'
  | 'undo';

export interface EditorSnapshot {
  subject: string;
  body: string;
}

export interface TemplateSelectorItem {
  key: string;
  label: string;
  status: TemplateStatusKind;
  statusLabel: string;
}

/** Formats a variable name as a double-curly placeholder token. */
export function formatVariableToken(varName: string): string {
  return `{{${varName}}}`;
}

/** Builds realistic localized sample values matching backend defaults. */
export function buildDefaultSampleVariables(
  allowedVariables: readonly string[],
  locale: string,
): Record<string, string> {
  const isPt = locale.trim().toLowerCase().startsWith('pt');
  const values: Record<string, string> = {};

  for (const name of allowedVariables) {
    switch (name) {
      case 'app_name':
        values[name] = 'Kit App';
        break;
      case 'user_name':
        values[name] = isPt ? 'Ana Silva' : 'Ada Lovelace';
        break;
      case 'action_url':
        values[name] = 'https://app.example.test/action?token=sample-token';
        break;
      case 'plan_name':
        values[name] = 'Kit Pro';
        break;
      case 'amount_display':
        values[name] = isPt ? 'R$ 49,00' : '$19.00';
        break;
      case 'expires_in':
        values[name] = isPt ? '30 minutos' : '30 minutes';
        break;
      case 'support_email':
        values[name] = 'support@example.test';
        break;
      default:
        values[name] = name;
        break;
    }
  }

  return values;
}

/** Counts whitespace-delimited words in a plain or Markdown string. */
export function countWords(text: string): number {
  const trimmed = text.trim();
  if (trimmed === '') {
    return 0;
  }
  return trimmed.split(/\s+/).length;
}

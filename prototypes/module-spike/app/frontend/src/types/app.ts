// Developer-owned frontend types (separate from src/types/generated/).

export type UiTheme = 'light' | 'dark' | 'system';

export type ToastNotice = {
  id: string;
  tone: 'info' | 'success' | 'warning' | 'error';
  title: string;
  description?: string;
};

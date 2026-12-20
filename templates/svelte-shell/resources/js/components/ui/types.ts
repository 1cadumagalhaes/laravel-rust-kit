/** Option rendered by the `Select` primitive. */
export interface SelectOption {
  value: string;
  label: string;
  disabled?: boolean;
}

/** Action rendered by the `DropdownMenu` primitive. */
export interface DropdownMenuAction {
  id: string;
  label: string;
  /** Optional secondary line, such as an e-mail address. */
  description?: string;
  /** Optional destination for navigation items; menus may ignore it. */
  href?: string;
  /** Optional method for navigation items; menus may ignore it. */
  method?: 'get' | 'post';
  disabled?: boolean;
  destructive?: boolean;
  separatorBefore?: boolean;
}

/** Tab rendered by the `Tabs` primitive. */
export interface TabItem {
  value: string;
  label: string;
  disabled?: boolean;
}

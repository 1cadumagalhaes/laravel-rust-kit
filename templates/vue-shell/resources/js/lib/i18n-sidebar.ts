/**
 * English and Brazilian Portuguese message catalogs for sidebar chrome:
 * rail collapse/expand toggle and collapsible navigation group labels.
 *
 * Registered idempotently by `AppSidebar.vue` via `registerMessages`.
 */
export const sidebarEnMessages: Readonly<Record<string, string>> = {
  'sidebar.collapse': 'Collapse sidebar',
  'sidebar.expand': 'Expand sidebar',
  'sidebar.group.workspace': 'Workspace',
  'sidebar.group.account': 'Account',
  'sidebar.group.admin': 'Administration',
  'sidebar.group.expand': 'Expand {group}',
  'sidebar.group.collapse': 'Collapse {group}',
  'sidebar.group.itemCount': '{group} ({count})',
};

/**
 * Brazilian Portuguese (`pt-BR`) catalog for sidebar chrome.
 * Uses natural phrasing with "você".
 */
export const sidebarPtBrMessages: Readonly<Record<string, string>> = {
  'sidebar.collapse': 'Recolher menu',
  'sidebar.expand': 'Expandir menu',
  'sidebar.group.workspace': 'Workspace',
  'sidebar.group.account': 'Conta',
  'sidebar.group.admin': 'Administração',
  'sidebar.group.expand': 'Expandir {group}',
  'sidebar.group.collapse': 'Recolher {group}',
  'sidebar.group.itemCount': '{group} ({count})',
};

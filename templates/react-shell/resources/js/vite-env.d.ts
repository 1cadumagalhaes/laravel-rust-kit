/// <reference types="vite/client" />
/// <reference types="node" />

import type { ShellProps } from './types/generated';

declare module '@inertiajs/core' {
  export interface InertiaConfig {
    sharedPageProps: ShellProps;
  }
}

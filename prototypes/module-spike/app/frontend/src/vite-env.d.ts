/// <reference types="vite/client" />
/// <reference types="node" />

import type { SharedProps } from './types/generated';

declare module '@inertiajs/core' {
  export interface InertiaConfig {
    sharedPageProps: SharedProps;
  }
}

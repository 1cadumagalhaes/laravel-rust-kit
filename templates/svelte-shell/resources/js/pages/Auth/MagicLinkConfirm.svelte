<script lang="ts">
  import MagicLink from './MagicLink.svelte';
  import type { MagicLinkPageProps } from '@/types/auth';

  let { mode, confirmUrl = null, csrfToken = null, status = null }: MagicLinkPageProps =
    $props();
</script>

<MagicLink {mode} {confirmUrl} {csrfToken} {status} />

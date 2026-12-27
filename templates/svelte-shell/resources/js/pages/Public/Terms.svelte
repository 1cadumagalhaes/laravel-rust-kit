<script lang="ts">
  import LegalDocumentView from '@/components/public/LegalDocumentView.svelte';
  import type { LegalDocumentProps } from '@/types/pages';

  let { title, subtitle, updatedAt, locale, meta, sections }: LegalDocumentProps = $props();
</script>

<LegalDocumentView
  documentKind="terms"
  {title}
  {subtitle}
  {updatedAt}
  {locale}
  {meta}
  {sections}
/>

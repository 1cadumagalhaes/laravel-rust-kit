<script lang="ts">
  import { Eye, EyeOff } from '@lucide/svelte';
  import type { FullAutoFill } from 'svelte/elements';
  import Input from '@/components/ui/Input.svelte';
  import { useI18n } from '@/lib/i18n.svelte';
  import { cn } from '@/lib/utils';

  interface Props {
    value?: string | number | null;
    id?: string;
    name?: string;
    autocomplete?: FullAutoFill;
    required?: boolean;
    disabled?: boolean;
    placeholder?: string;
    'aria-invalid'?: boolean | 'true' | 'false';
    'aria-describedby'?: string;
    class?: string;
  }

  let {
    value = $bindable(''),
    id = undefined,
    name = undefined,
    autocomplete = undefined,
    required = false,
    disabled = false,
    placeholder = undefined,
    'aria-invalid': ariaInvalid = undefined,
    'aria-describedby': ariaDescribedBy = undefined,
    class: className = undefined,
  }: Props = $props();

  const i18n = useI18n();
  const t = i18n.t;

  let visible = $state(false);

  /** Normalized for the DOM attribute: `aria-invalid` only accepts string tokens. */
  const ariaInvalidAttr = $derived(
    ariaInvalid === true ? 'true' : ariaInvalid === false ? 'false' : ariaInvalid,
  );

  const toggleLabel = $derived(
    visible ? t('validation.hidePassword') : t('validation.showPassword'),
  );

  function toggleVisibility(): void {
    if (disabled) {
      return;
    }
    visible = !visible;
  }
</script>

<div class="relative">
  <Input
    {id}
    {name}
    {autocomplete}
    {required}
    {disabled}
    {placeholder}
    type={visible ? 'text' : 'password'}
    aria-invalid={ariaInvalidAttr}
    aria-describedby={ariaDescribedBy}
    class={cn('pe-11', className)}
    bind:value
  />
  <button
    type="button"
    class="absolute inset-y-0 end-0 inline-flex min-h-10 min-w-10 items-center justify-center rounded-md text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50"
    {disabled}
    aria-label={toggleLabel}
    aria-pressed={visible}
    onclick={toggleVisibility}
  >
    {#if visible}
      <EyeOff class="size-4" aria-hidden="true" />
    {:else}
      <Eye class="size-4" aria-hidden="true" />
    {/if}
  </button>
</div>

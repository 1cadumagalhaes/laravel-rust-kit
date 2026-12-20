<script setup lang="ts">
import { ref } from 'vue';
import { Eye, EyeOff } from 'lucide-vue-next';
import Input from '@/components/ui/Input.vue';
import { useI18n } from '@/composables/useI18n';
import { cn } from '@/lib/utils';

const props = withDefaults(
  defineProps<{
    modelValue?: string | number | null;
    id?: string;
    name?: string;
    autocomplete?: string;
    required?: boolean;
    disabled?: boolean;
    placeholder?: string;
    ariaInvalid?: boolean | 'true' | 'false';
    ariaDescribedby?: string;
    class?: string;
  }>(),
  {
    modelValue: undefined,
    id: undefined,
    name: undefined,
    autocomplete: undefined,
    required: false,
    disabled: false,
    placeholder: undefined,
    ariaInvalid: undefined,
    ariaDescribedby: undefined,
    class: undefined,
  },
);

const emit = defineEmits<{
  (event: 'update:modelValue', value: string): void;
  (event: 'blur', value: FocusEvent): void;
  (event: 'focus', value: FocusEvent): void;
}>();

const { t } = useI18n();
const visible = ref(false);

function toggleVisibility(): void {
  if (props.disabled) {
    return;
  }
  visible.value = !visible.value;
}
</script>

<template>
  <div class="relative">
    <Input
      :id="props.id"
      :model-value="props.modelValue"
      :type="visible ? 'text' : 'password'"
      :name="props.name"
      :autocomplete="props.autocomplete"
      :required="props.required"
      :disabled="props.disabled"
      :placeholder="props.placeholder"
      :aria-invalid="
        props.ariaInvalid === true
          ? 'true'
          : props.ariaInvalid === false
            ? 'false'
            : props.ariaInvalid
      "
      :aria-describedby="props.ariaDescribedby"
      :class="cn('pe-11', props.class)"
      @update:model-value="emit('update:modelValue', $event)"
      @blur="emit('blur', $event)"
      @focus="emit('focus', $event)"
    />
    <button
      type="button"
      class="absolute inset-y-0 end-0 inline-flex min-h-10 min-w-10 items-center justify-center rounded-md text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50"
      :disabled="props.disabled"
      :aria-label="visible ? t('validation.hidePassword') : t('validation.showPassword')"
      :aria-pressed="visible"
      @click="toggleVisibility"
    >
      <EyeOff v-if="visible" class="size-4" aria-hidden="true" />
      <Eye v-else class="size-4" aria-hidden="true" />
    </button>
  </div>
</template>

<script setup lang="ts">
import { nextTick, useTemplateRef } from 'vue';
import { Head, useForm } from '@inertiajs/vue3';
import AppLayout from '../../layouts/AppLayout.vue';
import type { NotesIndexProps } from '../../types/generated';

const props = defineProps<NotesIndexProps>();

const form = useForm({
  title: '',
  body: '',
});

const titleInput = useTemplateRef<HTMLInputElement>('titleInput');
const bodyInput = useTemplateRef<HTMLTextAreaElement>('bodyInput');

function submitNote(): void {
  form.post(props.routePrefix, {
    preserveScroll: true,
    onSuccess: () => {
      form.reset();
    },
    onError: async (errors) => {
      await nextTick();
      if (errors.title) {
        titleInput.value?.focus();
      } else if (errors.body) {
        bodyInput.value?.focus();
      }
    },
  });
}
</script>

<template>
  <Head title="Notes" />

  <AppLayout>
    <section class="page-section" aria-labelledby="notes-heading">
      <h1 id="notes-heading" class="page-title">Notes</h1>

      <section class="card" aria-labelledby="notes-create-heading">
        <h2 id="notes-create-heading" class="card-heading">Create note</h2>

        <form v-if="props.canCreate" class="form-grid" @submit.prevent="submitNote">
          <div class="field">
            <label class="field__label" for="note-title">Title</label>
            <input
              id="note-title"
              ref="titleInput"
              v-model="form.title"
              class="field__input"
              type="text"
              name="title"
              required
              :aria-invalid="form.errors.title ? 'true' : undefined"
              :aria-describedby="form.errors.title ? 'note-title-error' : undefined"
            />
            <p v-if="form.errors.title" id="note-title-error" class="field__error" role="alert">
              {{ form.errors.title }}
            </p>
          </div>

          <div class="field">
            <label class="field__label" for="note-body">Body</label>
            <textarea
              id="note-body"
              ref="bodyInput"
              v-model="form.body"
              class="field__input"
              name="body"
              rows="3"
              required
              :aria-invalid="form.errors.body ? 'true' : undefined"
              :aria-describedby="form.errors.body ? 'note-body-error' : undefined"
            />
            <p v-if="form.errors.body" id="note-body-error" class="field__error" role="alert">
              {{ form.errors.body }}
            </p>
          </div>

          <button class="btn-primary" type="submit" :disabled="form.processing">
            {{ form.processing ? 'Saving...' : 'Save note' }}
          </button>
        </form>

        <p v-else class="muted-notice">
          You do not have permission to create notes.
        </p>
      </section>

      <section aria-labelledby="notes-list-heading">
        <h2 id="notes-list-heading" class="sr-only">Saved notes</h2>

        <p v-if="props.notes.length === 0" class="muted-notice">
          No notes yet.
        </p>

        <ul v-else class="item-list" aria-label="Notes">
          <li v-for="note in props.notes" :key="note.id" class="item-card">
            <h3 class="item-card__title">{{ note.title }}</h3>
            <p class="item-card__body">{{ note.body }}</p>
            <div class="item-card__meta">
              <time :datetime="note.createdAt">{{ note.createdAt }}</time>
            </div>
          </li>
        </ul>
      </section>
    </section>
  </AppLayout>
</template>

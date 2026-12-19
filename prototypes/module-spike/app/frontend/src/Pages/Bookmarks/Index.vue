<script setup lang="ts">
import { nextTick, useTemplateRef } from 'vue';
import { Head, useForm } from '@inertiajs/vue3';
import AppLayout from '../../layouts/AppLayout.vue';
import type { BookmarksIndexProps } from '../../types/generated';

const props = defineProps<BookmarksIndexProps>();

const form = useForm({
  title: '',
  url: '',
  tag: '',
});

const titleInput = useTemplateRef<HTMLInputElement>('titleInput');
const urlInput = useTemplateRef<HTMLInputElement>('urlInput');
const tagInput = useTemplateRef<HTMLInputElement>('tagInput');

function submitBookmark(): void {
  form
    .transform((data) => ({
      title: data.title,
      url: data.url,
      tag: data.tag.trim() === '' ? null : data.tag.trim(),
    }))
    .post(props.routePrefix, {
      preserveScroll: true,
      onSuccess: () => {
        form.reset();
      },
      onError: async (errors) => {
        await nextTick();
        if (errors.title) {
          titleInput.value?.focus();
        } else if (errors.url) {
          urlInput.value?.focus();
        } else if (errors.tag) {
          tagInput.value?.focus();
        }
      },
    });
}
</script>

<template>
  <Head title="Bookmarks" />

  <AppLayout>
    <section class="page-section" aria-labelledby="bookmarks-heading">
      <h1 id="bookmarks-heading" class="page-title">Bookmarks</h1>

      <section class="card" aria-labelledby="bookmarks-create-heading">
        <h2 id="bookmarks-create-heading" class="card-heading">Add bookmark</h2>

        <form v-if="props.canCreate" class="form-grid" @submit.prevent="submitBookmark">
          <div class="field">
            <label class="field__label" for="bookmark-title">Title</label>
            <input
              id="bookmark-title"
              ref="titleInput"
              v-model="form.title"
              class="field__input"
              type="text"
              name="title"
              required
              :aria-invalid="form.errors.title ? 'true' : undefined"
              :aria-describedby="form.errors.title ? 'bookmark-title-error' : undefined"
            />
            <p
              v-if="form.errors.title"
              id="bookmark-title-error"
              class="field__error"
              role="alert"
            >
              {{ form.errors.title }}
            </p>
          </div>

          <div class="field">
            <label class="field__label" for="bookmark-url">URL</label>
            <input
              id="bookmark-url"
              ref="urlInput"
              v-model="form.url"
              class="field__input"
              type="url"
              inputmode="url"
              name="url"
              required
              :aria-invalid="form.errors.url ? 'true' : undefined"
              :aria-describedby="form.errors.url ? 'bookmark-url-error' : undefined"
            />
            <p v-if="form.errors.url" id="bookmark-url-error" class="field__error" role="alert">
              {{ form.errors.url }}
            </p>
          </div>

          <div class="field">
            <label class="field__label" for="bookmark-tag">Tag (optional)</label>
            <input
              id="bookmark-tag"
              ref="tagInput"
              v-model="form.tag"
              class="field__input"
              type="text"
              name="tag"
              :aria-invalid="form.errors.tag ? 'true' : undefined"
              :aria-describedby="form.errors.tag ? 'bookmark-tag-error' : undefined"
            />
            <p v-if="form.errors.tag" id="bookmark-tag-error" class="field__error" role="alert">
              {{ form.errors.tag }}
            </p>
          </div>

          <button class="btn-primary" type="submit" :disabled="form.processing">
            {{ form.processing ? 'Saving...' : 'Save bookmark' }}
          </button>
        </form>

        <p v-else class="muted-notice">
          You do not have permission to create bookmarks.
        </p>
      </section>

      <section aria-labelledby="bookmarks-list-heading">
        <h2 id="bookmarks-list-heading" class="sr-only">Saved bookmarks</h2>

        <p v-if="props.bookmarks.length === 0" class="muted-notice">
          No bookmarks yet.
        </p>

        <ul v-else class="item-list" aria-label="Bookmarks">
          <li v-for="bookmark in props.bookmarks" :key="bookmark.id" class="item-card">
            <h3 class="item-card__title">{{ bookmark.title }}</h3>
            <p class="item-card__body">
              <a class="external-link" :href="bookmark.url" rel="noopener noreferrer">
                {{ bookmark.url }}
              </a>
            </p>
            <div class="item-card__meta">
              <span v-if="bookmark.tag" class="badge">{{ bookmark.tag }}</span>
              <time :datetime="bookmark.createdAt">{{ bookmark.createdAt }}</time>
            </div>
          </li>
        </ul>
      </section>
    </section>
  </AppLayout>
</template>

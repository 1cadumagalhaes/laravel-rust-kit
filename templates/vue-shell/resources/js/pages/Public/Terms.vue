<script setup lang="ts">
import { computed } from 'vue';
import { Head, Link } from '@inertiajs/vue3';
import Badge from '@/components/ui/Badge.vue';
import Card from '@/components/ui/Card.vue';
import CardContent from '@/components/ui/CardContent.vue';
import PublicLayout from '@/layouts/PublicLayout.vue';
import { useI18n } from '@/composables/useI18n';
import type { LegalDocumentProps } from '@/types/pages';

const props = defineProps<LegalDocumentProps>();

const { locale, t } = useI18n();

function hasControlOrWhitespace(value: string): boolean {
  for (let i = 0; i < value.length; i += 1) {
    const code = value.charCodeAt(i);
    if (code <= 0x20 || code === 0x7f || /\s/.test(value.charAt(i))) {
      return true;
    }
  }
  return false;
}

function safeMailto(raw: string | null | undefined): string | null {
  if (!raw) {
    return null;
  }
  const trimmed = raw.trim();
  if (trimmed === '' || hasControlOrWhitespace(trimmed)) {
    return null;
  }
  if (trimmed.includes('?') || trimmed.includes('#')) {
    return null;
  }
  const parts = trimmed.split('@');
  if (parts.length !== 2 || parts[0] === '' || parts[1] === '') {
    return null;
  }
  return `mailto:${trimmed}`;
}

function safeHttpUrl(raw: string | null | undefined): string | null {
  if (!raw) {
    return null;
  }
  const trimmed = raw.trim();
  if (trimmed === '') {
    return null;
  }
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      return null;
    }
    return parsed.href;
  } catch {
    return null;
  }
}

function primarySubtag(tag: string): string {
  return tag.trim().replace(/_/g, '-').toLowerCase().split('-')[0] ?? '';
}

const showLocaleNotice = computed(() => {
  const docTag = primarySubtag(props.locale);
  const uiTag = primarySubtag(locale.value.locale);
  return docTag !== '' && uiTag !== '' && docTag !== uiTag;
});

const lastUpdated = computed(() => props.updatedAt || props.meta.updatedAt);
const contactHref = computed(() => safeMailto(props.meta.contactEmail));
const websiteHref = computed(() => safeHttpUrl(props.meta.appUrl));

const inlineLinkClass =
  'rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card';
const actionLinkClass =
  'inline-flex min-h-10 items-center justify-center rounded-md border border-input bg-background px-4 py-2 text-sm font-medium text-foreground transition-colors hover:bg-accent hover:text-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card';
</script>

<template>
  <Head :title="props.title" />

  <PublicLayout :app-name="props.meta.appName" max-width="4xl">
    <div class="grid gap-8">
      <header class="grid gap-3">
        <div>
          <Badge variant="outline">{{ t('public.legal.termsBadge') }}</Badge>
        </div>
        <h1 class="text-3xl font-semibold tracking-tight text-foreground sm:text-4xl">
          {{ props.title }}
        </h1>
        <p class="max-w-2xl text-base leading-relaxed text-muted-foreground">
          {{ props.subtitle }}
        </p>
        <p v-if="showLocaleNotice" class="text-xs text-muted-foreground">
          {{ t('public.legal.localeNotice', { locale: props.locale }) }}
        </p>
      </header>

      <Card>
        <CardContent class="pt-6">
          <dl class="grid gap-4 sm:grid-cols-2">
            <div class="grid gap-1">
              <dt class="text-xs font-medium text-muted-foreground">
                {{ t('public.legal.companyLabel') }}
              </dt>
              <dd class="text-sm font-medium text-foreground">
                {{ props.meta.companyName }}
              </dd>
            </div>

            <div class="grid gap-1">
              <dt class="text-xs font-medium text-muted-foreground">
                {{ t('public.legal.updatedAtLabel') }}
              </dt>
              <dd class="text-sm font-medium text-foreground tabular-nums">
                {{ lastUpdated }}
              </dd>
            </div>

            <div class="grid gap-1">
              <dt class="text-xs font-medium text-muted-foreground">
                {{ t('public.legal.contactLabel') }}
              </dt>
              <dd class="min-w-0 text-sm text-foreground">
                <a
                  v-if="contactHref"
                  :href="contactHref"
                  :class="inlineLinkClass"
                  class="break-all"
                >
                  {{ props.meta.contactEmail }}
                </a>
                <span v-else class="break-all">{{ props.meta.contactEmail }}</span>
              </dd>
            </div>

            <div class="grid gap-1">
              <dt class="text-xs font-medium text-muted-foreground">
                {{ t('public.legal.websiteLabel') }}
              </dt>
              <dd class="min-w-0 text-sm text-foreground">
                <a
                  v-if="websiteHref"
                  :href="websiteHref"
                  target="_blank"
                  rel="noopener noreferrer"
                  :class="inlineLinkClass"
                  class="break-all"
                >
                  {{ props.meta.appUrl }}
                </a>
                <span v-else class="break-all">{{ props.meta.appUrl }}</span>
              </dd>
            </div>
          </dl>
        </CardContent>
      </Card>

      <nav
        v-if="props.sections.length > 0"
        :aria-label="t('public.legal.tocHeading')"
        class="rounded-xl border border-border bg-muted/30 p-5"
      >
        <p class="mb-3 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
          {{ t('public.legal.tocHeading') }}
        </p>
        <ol class="grid gap-2 sm:grid-cols-2">
          <li v-for="section in props.sections" :key="section.id">
            <a
              :href="`#${section.id}`"
              class="inline-flex min-h-8 items-center rounded-sm text-sm text-foreground transition-colors hover:text-primary hover:underline underline-offset-4 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              {{ section.heading }}
            </a>
          </li>
        </ol>
      </nav>

      <article v-if="props.sections.length > 0" class="grid gap-8">
        <section
          v-for="section in props.sections"
          :id="section.id"
          :key="section.id"
          class="scroll-mt-6 grid gap-2"
        >
          <h2 class="text-xl font-semibold tracking-tight text-foreground">
            {{ section.heading }}
          </h2>
          <p class="whitespace-pre-line text-sm leading-relaxed text-muted-foreground sm:text-base">
            {{ section.body }}
          </p>
        </section>
      </article>

      <Card>
        <CardContent class="flex flex-wrap items-center gap-3 pt-6">
          <Link href="/privacy" :class="actionLinkClass">
            {{ t('public.legal.readPrivacy') }}
          </Link>
          <Link href="/contact" :class="actionLinkClass">
            {{ t('public.legal.contactTeam') }}
          </Link>
        </CardContent>
      </Card>
    </div>
  </PublicLayout>
</template>

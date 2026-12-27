<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { Link, router } from '@inertiajs/vue3';
import { ShieldCheck } from 'lucide-vue-next';
import Button from '@/components/ui/Button.vue';
import Switch from '@/components/ui/Switch.vue';
import { useI18n } from '@/composables/useI18n';
import { useShell } from '@/composables/useShell';
import {
  OPEN_CONSENT_BANNER_EVENT,
  applyTelemetry,
  identifyAnalyticsUser,
  readStoredConsent,
  resetAnalyticsUser,
  saveStoredConsent,
  syncPrivacyConsent,
  type TelemetryConsentRecord,
} from '@/lib/telemetry';

const { telemetry, user } = useShell();
const { t, locale } = useI18n();

const policyVersion = computed(() => telemetry.value?.consentPolicyVersion || '2026-12');

const visible = ref(false);
const expanded = ref(false);
const analyticsEnabled = ref(false);
const errorReportingEnabled = ref(false);
const currentConsent = ref<TelemetryConsentRecord | null>(null);

function syncAnalyticsIdentity(): void {
  if (user.value?.id && currentConsent.value?.analytics) {
    identifyAnalyticsUser(user.value.id, { locale: locale.value.locale });
  } else if (!user.value) {
    resetAnalyticsUser();
  }
}

function openBanner(): void {
  const stored = readStoredConsent(policyVersion.value);
  if (stored) {
    analyticsEnabled.value = stored.analytics;
    errorReportingEnabled.value = stored.errorReporting;
  }
  expanded.value = true;
  visible.value = true;
}

function persist(analytics: boolean, errorReporting: boolean): void {
  const record: TelemetryConsentRecord = {
    essential: true,
    analytics,
    errorReporting,
    policyVersion: policyVersion.value,
    updatedAt: new Date().toISOString(),
  };

  saveStoredConsent(record);
  currentConsent.value = record;
  analyticsEnabled.value = analytics;
  errorReportingEnabled.value = errorReporting;
  visible.value = false;
  expanded.value = false;

  void syncPrivacyConsent(record, Boolean(user.value));

  applyTelemetry(telemetry.value, record);
  syncAnalyticsIdentity();

  if ((record.analytics || record.errorReporting) && telemetry.value?.enabled !== true) {
    router.reload({
      only: ['telemetry'],
    });
  }
}

function acceptAll(): void {
  persist(true, true);
}

function essentialOnly(): void {
  persist(false, false);
}

function savePreferences(): void {
  persist(analyticsEnabled.value, errorReportingEnabled.value);
}

function toggleDetails(): void {
  expanded.value = !expanded.value;
}

onMounted(() => {
  window.addEventListener(OPEN_CONSENT_BANNER_EVENT, openBanner);
  const stored = readStoredConsent(policyVersion.value);
  if (stored) {
    currentConsent.value = stored;
    analyticsEnabled.value = stored.analytics;
    errorReportingEnabled.value = stored.errorReporting;
    visible.value = false;
    applyTelemetry(telemetry.value, stored);
    syncAnalyticsIdentity();
  } else if (telemetry.value?.configured !== false) {
    visible.value = true;
  }
});

onBeforeUnmount(() => {
  window.removeEventListener(OPEN_CONSENT_BANNER_EVENT, openBanner);
});

watch(telemetry, (next) => {
  if (currentConsent.value) {
    applyTelemetry(next, currentConsent.value);
    syncAnalyticsIdentity();
  }
});

watch(
  () => user.value?.id ?? null,
  () => {
    syncAnalyticsIdentity();
  },
);
</script>

<template>
  <Transition
    enter-active-class="transition-opacity duration-200 ease-out"
    enter-from-class="opacity-0"
    enter-to-class="opacity-100"
    leave-active-class="transition-opacity duration-150 ease-in"
    leave-from-class="opacity-100"
    leave-to-class="opacity-0"
  >
    <div
      v-if="visible"
      role="region"
      :aria-label="t('consent.regionLabel')"
      class="fixed inset-x-4 bottom-4 z-40 mx-auto max-w-3xl rounded-xl border border-border bg-card p-4 text-card-foreground shadow-lg sm:p-5"
    >
      <div class="grid gap-4">
        <div class="flex items-start gap-3">
          <span
            class="mt-0.5 flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
            aria-hidden="true"
          >
            <ShieldCheck class="size-4" />
          </span>

          <div class="grid min-w-0 flex-1 gap-1">
            <h2 class="text-sm font-semibold leading-snug text-foreground">
              {{ t('consent.title') }}
            </h2>
            <p class="text-xs leading-relaxed text-muted-foreground sm:text-sm">
              {{ t('consent.description') }}
              <Link
                href="/privacy"
                class="font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card rounded-sm"
              >
                {{ t('consent.privacyLink') }}
              </Link>
            </p>
          </div>
        </div>

        <div
          v-if="expanded"
          id="consent-details-panel"
          class="grid gap-3 rounded-lg border border-border bg-muted/30 p-3 sm:p-4"
        >
          <div class="flex items-center justify-between gap-4">
            <div class="grid gap-0.5">
              <label for="consent-essential" class="text-sm font-medium text-foreground">
                {{ t('consent.essential.title') }}
              </label>
              <p class="text-xs text-muted-foreground">
                {{ t('consent.essential.description') }}
              </p>
            </div>
            <div class="flex shrink-0 items-center gap-2">
              <span class="text-xs font-medium text-muted-foreground">
                {{ t('consent.essentialAlwaysOn') }}
              </span>
              <Switch
                id="consent-essential"
                :model-value="true"
                disabled
                :aria-label="t('consent.essential.title')"
              />
            </div>
          </div>

          <div class="flex items-center justify-between gap-4 border-t border-border/70 pt-3">
            <div class="grid gap-0.5">
              <label for="consent-analytics" class="text-sm font-medium text-foreground">
                {{ t('consent.analytics.title') }}
              </label>
              <p class="text-xs text-muted-foreground">
                {{ t('consent.analytics.description') }}
              </p>
            </div>
            <Switch
              id="consent-analytics"
              v-model="analyticsEnabled"
              :aria-label="t('consent.analytics.title')"
            />
          </div>

          <div class="flex items-center justify-between gap-4 border-t border-border/70 pt-3">
            <div class="grid gap-0.5">
              <label for="consent-error-reporting" class="text-sm font-medium text-foreground">
                {{ t('consent.errorReporting.title') }}
              </label>
              <p class="text-xs text-muted-foreground">
                {{ t('consent.errorReporting.description') }}
              </p>
            </div>
            <Switch
              id="consent-error-reporting"
              v-model="errorReportingEnabled"
              :aria-label="t('consent.errorReporting.title')"
            />
          </div>
        </div>

        <div class="flex flex-wrap items-center justify-end gap-2">
          <Button
            variant="ghost"
            size="sm"
            :aria-expanded="expanded"
            :aria-controls="expanded ? 'consent-details-panel' : undefined"
            @click="toggleDetails"
          >
            {{ expanded ? t('consent.hideDetails') : t('consent.customize') }}
          </Button>
          <Button variant="outline" size="sm" @click="essentialOnly">
            {{ t('consent.essentialOnly') }}
          </Button>
          <Button v-if="expanded" variant="secondary" size="sm" @click="savePreferences">
            {{ t('consent.savePreferences') }}
          </Button>
          <Button size="sm" @click="acceptAll">
            {{ t('consent.acceptAll') }}
          </Button>
        </div>
      </div>
    </div>
  </Transition>
</template>

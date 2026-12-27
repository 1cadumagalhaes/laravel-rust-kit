<script lang="ts">
import { registerMessages } from '@/lib/i18n';
import { shellPtrEnMessages, shellPtrPtBrMessages } from '@/lib/i18n-shell-ptr';

registerMessages('en', shellPtrEnMessages);
registerMessages('pt-BR', shellPtrPtBrMessages);
</script>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue';
import { router } from '@inertiajs/vue3';
import { ArrowDown, Check, RefreshCw } from 'lucide-vue-next';
import { useI18n } from '@/composables/useI18n';

type PullState = 'idle' | 'pulling' | 'ready' | 'refreshing' | 'done';

const ENGAGE_DELTA_Y = 10;
const DIRECTION_RATIO = 1.5;
const DAMPING = 0.45;
const PULL_THRESHOLD = 64;
const MAX_PULL_HEIGHT = 88;
const REFRESHING_HEIGHT = 48;
const REFRESH_TIMEOUT_MS = 4000;
const DONE_HOLD_MS = 550;
const EXCLUDED_SELECTOR =
  'input, textarea, select, [contenteditable="true"], iframe, [data-no-pull-refresh]';

const { t } = useI18n();

const state = ref<PullState>('idle');
const pullHeight = ref(0);
const isDragging = ref(false);

let startX = 0;
let startY = 0;
let tracking = false;
let engaged = false;
let touchMoveAttached = false;
let refreshTimer: number | null = null;
let doneTimer: number | null = null;
let unmounted = false;

const isLiveStatus = computed(
  () => state.value === 'ready' || state.value === 'refreshing' || state.value === 'done',
);

const statusLabel = computed(() => {
  switch (state.value) {
    case 'ready':
      return t('shell.pullToRefresh.release');
    case 'refreshing':
      return t('shell.pullToRefresh.refreshing');
    case 'done':
      return t('shell.pullToRefresh.updated');
    default:
      return t('shell.pullToRefresh.pull');
  }
});

const progressPercent = computed(() => {
  if (state.value === 'refreshing' || state.value === 'done' || state.value === 'ready') {
    return 100;
  }
  return Math.min(100, Math.round((pullHeight.value / PULL_THRESHOLD) * 100));
});

const arrowRotationDeg = computed(() => {
  if (state.value === 'ready') {
    return 180;
  }
  return Math.min(180, Math.round((pullHeight.value / PULL_THRESHOLD) * 180));
});

const containerStyle = computed(() => ({
  height: `${pullHeight.value}px`,
  opacity: state.value === 'idle' ? 0 : Math.min(1, pullHeight.value / 32),
}));

const progressStyle = computed(() => ({
  width: `${progressPercent.value}%`,
}));

const arrowStyle = computed(() => ({
  transform: `rotate(${arrowRotationDeg.value}deg)`,
}));

function isAtTop(): boolean {
  return window.scrollY <= 0 && document.documentElement.scrollTop <= 0;
}

function isExcludedTarget(target: EventTarget | null): boolean {
  const el =
    target instanceof Element ? target : target instanceof Node ? target.parentElement : null;
  if (!el) {
    return false;
  }
  return el.closest(EXCLUDED_SELECTOR) !== null;
}

function hasScrolledAncestor(target: EventTarget | null): boolean {
  let node =
    target instanceof HTMLElement
      ? target
      : target instanceof Node
        ? target.parentElement
        : null;
  while (node && node !== document.body && node !== document.documentElement) {
    if (node.scrollHeight > node.clientHeight && node.scrollTop > 0) {
      const overflowY = window.getComputedStyle(node).overflowY;
      if (overflowY === 'auto' || overflowY === 'scroll') {
        return true;
      }
    }
    node = node.parentElement;
  }
  return false;
}

function detachTouchMove(): void {
  if (touchMoveAttached && typeof window !== 'undefined') {
    window.removeEventListener('touchmove', onTouchMove);
    touchMoveAttached = false;
  }
}

function clearTimers(): void {
  if (typeof window === 'undefined') {
    refreshTimer = null;
    doneTimer = null;
    return;
  }
  if (refreshTimer !== null) {
    window.clearTimeout(refreshTimer);
    refreshTimer = null;
  }
  if (doneTimer !== null) {
    window.clearTimeout(doneTimer);
    doneTimer = null;
  }
}

function resetPull(): void {
  detachTouchMove();
  tracking = false;
  engaged = false;
  isDragging.value = false;
  pullHeight.value = 0;
  if (state.value === 'pulling' || state.value === 'ready') {
    state.value = 'idle';
  }
}

function triggerRefresh(): void {
  state.value = 'refreshing';
  isDragging.value = false;
  pullHeight.value = REFRESHING_HEIGHT;

  let finished = false;
  const finishRefresh = (): void => {
    if (finished) {
      return;
    }
    finished = true;
    if (refreshTimer !== null) {
      window.clearTimeout(refreshTimer);
      refreshTimer = null;
    }
    if (unmounted) {
      return;
    }
    state.value = 'done';
    doneTimer = window.setTimeout(() => {
      doneTimer = null;
      if (unmounted) {
        return;
      }
      state.value = 'idle';
      pullHeight.value = 0;
    }, DONE_HOLD_MS);
  };

  refreshTimer = window.setTimeout(finishRefresh, REFRESH_TIMEOUT_MS);
  // Inertia v3 `router.reload()` always sets preserveState and preserveScroll to true
  // and omits them from `ReloadOptions`.
  router.reload({
    onFinish: finishRefresh,
  });
}

function onTouchStart(event: TouchEvent): void {
  if (state.value === 'refreshing' || state.value === 'done') {
    return;
  }
  if (event.touches.length !== 1 || !isAtTop()) {
    return;
  }
  if (isExcludedTarget(event.target) || hasScrolledAncestor(event.target)) {
    return;
  }
  const touch = event.touches[0];
  if (!touch) {
    return;
  }
  startX = touch.clientX;
  startY = touch.clientY;
  tracking = true;
  engaged = false;
  if (!touchMoveAttached) {
    window.addEventListener('touchmove', onTouchMove, { passive: false });
    touchMoveAttached = true;
  }
}

function onTouchMove(event: TouchEvent): void {
  if (!tracking || state.value === 'refreshing' || state.value === 'done') {
    return;
  }
  if (event.touches.length !== 1) {
    resetPull();
    return;
  }
  const touch = event.touches[0];
  if (!touch) {
    resetPull();
    return;
  }
  const deltaX = touch.clientX - startX;
  const deltaY = touch.clientY - startY;

  if (!engaged) {
    if (!isAtTop() || deltaY < -5) {
      resetPull();
      return;
    }
    if (deltaY > ENGAGE_DELTA_Y) {
      if (deltaY > Math.abs(deltaX) * DIRECTION_RATIO) {
        engaged = true;
        isDragging.value = true;
      } else {
        resetPull();
        return;
      }
    } else {
      return;
    }
  }

  if (deltaY <= 0 || !isAtTop()) {
    pullHeight.value = 0;
    state.value = 'idle';
    return;
  }

  if (event.cancelable) {
    event.preventDefault();
  }
  const damped = Math.min(MAX_PULL_HEIGHT, Math.round(deltaY * DAMPING));
  pullHeight.value = damped;
  state.value = damped >= PULL_THRESHOLD ? 'ready' : 'pulling';
}

function onTouchEnd(): void {
  detachTouchMove();
  if (!tracking) {
    return;
  }
  const shouldRefresh = engaged && state.value === 'ready';
  tracking = false;
  engaged = false;
  isDragging.value = false;

  if (shouldRefresh) {
    triggerRefresh();
  } else {
    pullHeight.value = 0;
    if (state.value === 'pulling' || state.value === 'ready') {
      state.value = 'idle';
    }
  }
}

function onTouchCancel(): void {
  if (state.value === 'refreshing' || state.value === 'done') {
    detachTouchMove();
    tracking = false;
    engaged = false;
    isDragging.value = false;
    return;
  }
  resetPull();
}

onMounted(() => {
  if (typeof window === 'undefined') {
    return;
  }
  window.addEventListener('touchstart', onTouchStart, { passive: true });
  window.addEventListener('touchend', onTouchEnd, { passive: true });
  window.addEventListener('touchcancel', onTouchCancel, { passive: true });
});

onUnmounted(() => {
  unmounted = true;
  detachTouchMove();
  clearTimers();
  if (typeof window !== 'undefined') {
    window.removeEventListener('touchstart', onTouchStart);
    window.removeEventListener('touchend', onTouchEnd);
    window.removeEventListener('touchcancel', onTouchCancel);
  }
});
</script>

<template>
  <div
    :role="isLiveStatus ? 'status' : undefined"
    :aria-live="isLiveStatus ? 'polite' : undefined"
    :aria-hidden="isLiveStatus ? undefined : 'true'"
    :style="containerStyle"
    :class="[
      isDragging
        ? 'transition-opacity duration-150 ease-out'
        : 'transition-[height,opacity] duration-200 ease-out',
      state === 'idle' ? 'border-b-0' : 'border-b border-border/70',
    ]"
    class="relative w-full overflow-hidden bg-muted/30 md:rounded-t-xl"
  >
    <div class="flex h-full items-center justify-center gap-2 px-4 text-xs font-medium">
      <Check
        v-if="state === 'done'"
        class="size-4 shrink-0 text-success"
        aria-hidden="true"
      />
      <RefreshCw
        v-else-if="state === 'refreshing'"
        class="size-4 shrink-0 text-primary motion-safe:animate-spin"
        aria-hidden="true"
      />
      <ArrowDown
        v-else
        class="size-4 shrink-0 transition-transform duration-150 ease-out"
        :class="state === 'ready' ? 'text-primary' : 'text-muted-foreground'"
        :style="arrowStyle"
        aria-hidden="true"
      />
      <span
        :class="
          state === 'done'
            ? 'text-foreground'
            : state === 'ready' || state === 'refreshing'
              ? 'text-primary'
              : 'text-muted-foreground'
        "
        v-text="statusLabel"
      />
    </div>
    <div
      class="pointer-events-none absolute inset-x-0 bottom-0 h-0.5 bg-transparent"
      aria-hidden="true"
    >
      <div
        class="h-full bg-primary transition-[width] duration-150 ease-out"
        :style="progressStyle"
      />
    </div>
  </div>
</template>

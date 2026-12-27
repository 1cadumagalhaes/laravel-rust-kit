<script lang="ts">
  import { onMount } from 'svelte';
  import { router } from '@inertiajs/svelte';
  import { ArrowDown, Check, RefreshCw } from '@lucide/svelte';
  import { registerMessages } from '@/lib/i18n';
  import { shellPtrEnMessages, shellPtrPtBrMessages } from '@/lib/i18n-shell-ptr';
  import { useI18n } from '@/lib/i18n.svelte';

  registerMessages('en', shellPtrEnMessages);
  registerMessages('pt-BR', shellPtrPtBrMessages);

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

  const i18n = useI18n();
  const t = i18n.t;

  let pullState = $state<PullState>('idle');
  let pullHeight = $state(0);
  let isDragging = $state(false);

  let startX = 0;
  let startY = 0;
  let tracking = false;
  let engaged = false;
  let touchMoveAttached = false;
  let refreshTimer: number | null = null;
  let doneTimer: number | null = null;
  let unmounted = false;

  const isLiveStatus = $derived(
    pullState === 'ready' || pullState === 'refreshing' || pullState === 'done',
  );

  const statusLabel = $derived.by(() => {
    switch (pullState) {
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

  const progressPercent = $derived.by(() => {
    if (pullState === 'refreshing' || pullState === 'done' || pullState === 'ready') {
      return 100;
    }
    return Math.min(100, Math.round((pullHeight / PULL_THRESHOLD) * 100));
  });

  const arrowRotationDeg = $derived.by(() => {
    if (pullState === 'ready') {
      return 180;
    }
    return Math.min(180, Math.round((pullHeight / PULL_THRESHOLD) * 180));
  });

  const containerOpacity = $derived(
    pullState === 'idle' ? 0 : Math.min(1, pullHeight / 32),
  );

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
    isDragging = false;
    pullHeight = 0;
    if (pullState === 'pulling' || pullState === 'ready') {
      pullState = 'idle';
    }
  }

  function triggerRefresh(): void {
    pullState = 'refreshing';
    isDragging = false;
    pullHeight = REFRESHING_HEIGHT;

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
      pullState = 'done';
      doneTimer = window.setTimeout(() => {
        doneTimer = null;
        if (unmounted) {
          return;
        }
        pullState = 'idle';
        pullHeight = 0;
      }, DONE_HOLD_MS);
    };

    refreshTimer = window.setTimeout(finishRefresh, REFRESH_TIMEOUT_MS);
    router.reload({
      onFinish: finishRefresh,
    });
  }

  function onTouchStart(event: TouchEvent): void {
    if (pullState === 'refreshing' || pullState === 'done') {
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
    if (!tracking || pullState === 'refreshing' || pullState === 'done') {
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
          isDragging = true;
        } else {
          resetPull();
          return;
        }
      } else {
        return;
      }
    }

    if (deltaY <= 0 || !isAtTop()) {
      pullHeight = 0;
      pullState = 'idle';
      return;
    }

    if (event.cancelable) {
      event.preventDefault();
    }
    const damped = Math.min(MAX_PULL_HEIGHT, Math.round(deltaY * DAMPING));
    pullHeight = damped;
    pullState = damped >= PULL_THRESHOLD ? 'ready' : 'pulling';
  }

  function onTouchEnd(): void {
    detachTouchMove();
    if (!tracking) {
      return;
    }
    const shouldRefresh = engaged && pullState === 'ready';
    tracking = false;
    engaged = false;
    isDragging = false;

    if (shouldRefresh) {
      triggerRefresh();
    } else {
      pullHeight = 0;
      if (pullState === 'pulling' || pullState === 'ready') {
        pullState = 'idle';
      }
    }
  }

  function onTouchCancel(): void {
    if (pullState === 'refreshing' || pullState === 'done') {
      detachTouchMove();
      tracking = false;
      engaged = false;
      isDragging = false;
      return;
    }
    resetPull();
  }

  onMount(() => {
    window.addEventListener('touchstart', onTouchStart, { passive: true });
    window.addEventListener('touchend', onTouchEnd, { passive: true });
    window.addEventListener('touchcancel', onTouchCancel, { passive: true });

    return () => {
      unmounted = true;
      detachTouchMove();
      clearTimers();
      window.removeEventListener('touchstart', onTouchStart);
      window.removeEventListener('touchend', onTouchEnd);
      window.removeEventListener('touchcancel', onTouchCancel);
    };
  });
</script>

<div
  role={isLiveStatus ? 'status' : undefined}
  aria-live={isLiveStatus ? 'polite' : undefined}
  aria-hidden={isLiveStatus ? undefined : 'true'}
  style:height="{pullHeight}px"
  style:opacity={containerOpacity}
  class={[
    'relative w-full overflow-hidden bg-muted/30 md:rounded-t-xl',
    isDragging
      ? 'transition-opacity duration-150 ease-out'
      : 'transition-[height,opacity] duration-200 ease-out',
    pullState === 'idle' ? 'border-b-0' : 'border-b border-border/70',
  ]}
>
  <div class="flex h-full items-center justify-center gap-2 px-4 text-xs font-medium">
    {#if pullState === 'done'}
      <Check class="size-4 shrink-0 text-success" aria-hidden="true" />
    {:else if pullState === 'refreshing'}
      <RefreshCw
        class="size-4 shrink-0 text-primary motion-safe:animate-spin"
        aria-hidden="true"
      />
    {:else}
      <ArrowDown
        class={[
          'size-4 shrink-0 transition-transform duration-150 ease-out',
          pullState === 'ready' ? 'text-primary' : 'text-muted-foreground',
        ]}
        style="transform: rotate({arrowRotationDeg}deg)"
        aria-hidden="true"
      />
    {/if}
    <span
      class={pullState === 'done'
        ? 'text-foreground'
        : pullState === 'ready' || pullState === 'refreshing'
          ? 'text-primary'
          : 'text-muted-foreground'}
    >
      {statusLabel}
    </span>
  </div>
  <div
    class="pointer-events-none absolute inset-x-0 bottom-0 h-0.5 bg-transparent"
    aria-hidden="true"
  >
    <div
      class="h-full bg-primary transition-[width] duration-150 ease-out"
      style:width="{progressPercent}%"
    ></div>
  </div>
</div>

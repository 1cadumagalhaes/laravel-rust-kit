import { useEffect, useRef, useState } from 'react';
import { router } from '@inertiajs/react';
import { ArrowDown, Check, RefreshCw } from 'lucide-react';
import { useI18n } from '@/hooks/useI18n';
import { cn } from '@/lib/utils';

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

export function PullToRefresh() {
  const { t } = useI18n();

  const [state, setState] = useState<PullState>('idle');
  const [pullHeight, setPullHeight] = useState(0);
  const [isDragging, setIsDragging] = useState(false);

  const stateRef = useRef<PullState>('idle');
  const startXRef = useRef(0);
  const startYRef = useRef(0);
  const trackingRef = useRef(false);
  const engagedRef = useRef(false);
  const touchMoveAttachedRef = useRef(false);
  const refreshTimerRef = useRef<number | null>(null);
  const doneTimerRef = useRef<number | null>(null);
  const unmountedRef = useRef(false);

  function updateState(next: PullState): void {
    stateRef.current = next;
    setState(next);
  }

  useEffect(() => {
    unmountedRef.current = false;

    function clearTimers(): void {
      if (refreshTimerRef.current !== null) {
        window.clearTimeout(refreshTimerRef.current);
        refreshTimerRef.current = null;
      }
      if (doneTimerRef.current !== null) {
        window.clearTimeout(doneTimerRef.current);
        doneTimerRef.current = null;
      }
    }

    function detachTouchMove(): void {
      if (touchMoveAttachedRef.current) {
        window.removeEventListener('touchmove', onTouchMove);
        touchMoveAttachedRef.current = false;
      }
    }

    function resetPull(): void {
      detachTouchMove();
      trackingRef.current = false;
      engagedRef.current = false;
      setIsDragging(false);
      setPullHeight(0);
      if (stateRef.current === 'pulling' || stateRef.current === 'ready') {
        updateState('idle');
      }
    }

    function triggerRefresh(): void {
      updateState('refreshing');
      setIsDragging(false);
      setPullHeight(REFRESHING_HEIGHT);

      let finished = false;
      const finishRefresh = (): void => {
        if (finished) {
          return;
        }
        finished = true;
        if (refreshTimerRef.current !== null) {
          window.clearTimeout(refreshTimerRef.current);
          refreshTimerRef.current = null;
        }
        if (unmountedRef.current) {
          return;
        }
        updateState('done');
        doneTimerRef.current = window.setTimeout(() => {
          doneTimerRef.current = null;
          if (unmountedRef.current) {
            return;
          }
          updateState('idle');
          setPullHeight(0);
        }, DONE_HOLD_MS);
      };

      refreshTimerRef.current = window.setTimeout(finishRefresh, REFRESH_TIMEOUT_MS);
      router.reload({
        onFinish: finishRefresh,
      });
    }

    function onTouchStart(event: TouchEvent): void {
      if (stateRef.current === 'refreshing' || stateRef.current === 'done') {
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
      startXRef.current = touch.clientX;
      startYRef.current = touch.clientY;
      trackingRef.current = true;
      engagedRef.current = false;
      if (!touchMoveAttachedRef.current) {
        window.addEventListener('touchmove', onTouchMove, { passive: false });
        touchMoveAttachedRef.current = true;
      }
    }

    function onTouchMove(event: TouchEvent): void {
      if (
        !trackingRef.current ||
        stateRef.current === 'refreshing' ||
        stateRef.current === 'done'
      ) {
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
      const deltaX = touch.clientX - startXRef.current;
      const deltaY = touch.clientY - startYRef.current;

      if (!engagedRef.current) {
        if (!isAtTop() || deltaY < -5) {
          resetPull();
          return;
        }
        if (deltaY > ENGAGE_DELTA_Y) {
          if (deltaY > Math.abs(deltaX) * DIRECTION_RATIO) {
            engagedRef.current = true;
            setIsDragging(true);
          } else {
            resetPull();
            return;
          }
        } else {
          return;
        }
      }

      if (deltaY <= 0 || !isAtTop()) {
        setPullHeight(0);
        updateState('idle');
        return;
      }

      if (event.cancelable) {
        event.preventDefault();
      }
      const damped = Math.min(MAX_PULL_HEIGHT, Math.round(deltaY * DAMPING));
      setPullHeight(damped);
      updateState(damped >= PULL_THRESHOLD ? 'ready' : 'pulling');
    }

    function onTouchEnd(): void {
      detachTouchMove();
      if (!trackingRef.current) {
        return;
      }
      const shouldRefresh = engagedRef.current && stateRef.current === 'ready';
      trackingRef.current = false;
      engagedRef.current = false;
      setIsDragging(false);

      if (shouldRefresh) {
        triggerRefresh();
      } else {
        setPullHeight(0);
        if (stateRef.current === 'pulling' || stateRef.current === 'ready') {
          updateState('idle');
        }
      }
    }

    function onTouchCancel(): void {
      if (stateRef.current === 'refreshing' || stateRef.current === 'done') {
        detachTouchMove();
        trackingRef.current = false;
        engagedRef.current = false;
        setIsDragging(false);
        return;
      }
      resetPull();
    }

    window.addEventListener('touchstart', onTouchStart, { passive: true });
    window.addEventListener('touchend', onTouchEnd, { passive: true });
    window.addEventListener('touchcancel', onTouchCancel, { passive: true });

    return () => {
      unmountedRef.current = true;
      detachTouchMove();
      clearTimers();
      window.removeEventListener('touchstart', onTouchStart);
      window.removeEventListener('touchend', onTouchEnd);
      window.removeEventListener('touchcancel', onTouchCancel);
    };
  }, []);

  const isLiveStatus = state === 'ready' || state === 'refreshing' || state === 'done';

  const statusLabel = (() => {
    switch (state) {
      case 'ready':
        return t('shell.pullToRefresh.release');
      case 'refreshing':
        return t('shell.pullToRefresh.refreshing');
      case 'done':
        return t('shell.pullToRefresh.updated');
      default:
        return t('shell.pullToRefresh.pull');
    }
  })();

  const progressPercent =
    state === 'refreshing' || state === 'done' || state === 'ready'
      ? 100
      : Math.min(100, Math.round((pullHeight / PULL_THRESHOLD) * 100));

  const arrowRotationDeg =
    state === 'ready' ? 180 : Math.min(180, Math.round((pullHeight / PULL_THRESHOLD) * 180));

  return (
    <div
      role={isLiveStatus ? 'status' : undefined}
      aria-live={isLiveStatus ? 'polite' : undefined}
      aria-hidden={isLiveStatus ? undefined : 'true'}
      style={{
        height: `${pullHeight}px`,
        opacity: state === 'idle' ? 0 : Math.min(1, pullHeight / 32),
      }}
      className={cn(
        'relative w-full overflow-hidden bg-muted/30 md:rounded-t-xl',
        isDragging
          ? 'transition-opacity duration-150 ease-out'
          : 'transition-[height,opacity] duration-200 ease-out',
        state === 'idle' ? 'border-b-0' : 'border-b border-border/70',
      )}
    >
      <div className="flex h-full items-center justify-center gap-2 px-4 text-xs font-medium">
        {state === 'done' ? (
          <Check className="size-4 shrink-0 text-success" aria-hidden="true" />
        ) : state === 'refreshing' ? (
          <RefreshCw
            className="size-4 shrink-0 text-primary motion-safe:animate-spin"
            aria-hidden="true"
          />
        ) : (
          <ArrowDown
            className={cn(
              'size-4 shrink-0 transition-transform duration-150 ease-out',
              state === 'ready' ? 'text-primary' : 'text-muted-foreground',
            )}
            style={{ transform: `rotate(${arrowRotationDeg}deg)` }}
            aria-hidden="true"
          />
        )}
        <span
          className={
            state === 'done'
              ? 'text-foreground'
              : state === 'ready' || state === 'refreshing'
                ? 'text-primary'
                : 'text-muted-foreground'
          }
        >
          {statusLabel}
        </span>
      </div>
      <div
        className="pointer-events-none absolute inset-x-0 bottom-0 h-0.5 bg-transparent"
        aria-hidden="true"
      >
        <div
          className="h-full bg-primary transition-[width] duration-150 ease-out"
          style={{ width: `${progressPercent}%` }}
        />
      </div>
    </div>
  );
}

export default PullToRefresh;

import { FC, useEffect } from 'react';

import { playbackManager } from '../services/playback';
import { playbackSettings } from '../services/playbackSettings';
import { useQueueStore } from '../stores/queue/queueStore';
import { useSoundStore } from '../stores/soundStore';
import { isAndroidRuntime, isAndroidTvRuntime } from '../utils/runtime';

// Hardware D-pad / keypad & Android TV remote support.
// Android TV remotes and keypad phones send directional arrow keydown events,
// media transport keys, Enter/Select, and Back.

export type DpadDirection = 'up' | 'down' | 'left' | 'right';

const FOCUSABLE_SELECTOR = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled]):not([type="hidden"])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  'summary',
  '[tabindex]:not([tabindex="-1"])',
  '[role="button"]:not([aria-disabled="true"])',
  '[role="tab"]:not([aria-disabled="true"])',
  '[role="menuitem"]:not([aria-disabled="true"])',
  '[role="option"]:not([aria-disabled="true"])',
].join(', ');

const TEXT_ENTRY_SELECTOR =
  'input:not([type="range"]):not([type="checkbox"]):not([type="radio"]):not([type="button"]):not([type="submit"]), textarea, select, [contenteditable="true"]';

const VOLUME_STEP = 0.05;
const SEEK_STEP_SEC = 10;

const isVisible = (element: HTMLElement): boolean => {
  if (element.closest('[aria-hidden="true"]')) {
    return false;
  }
  const style = window.getComputedStyle(element);
  if (style.display === 'none' || style.visibility === 'hidden') {
    return false;
  }
  const rect = element.getBoundingClientRect();
  return rect.width > 0 && rect.height > 0;
};

const getFocusableElements = (): HTMLElement[] =>
  Array.from(document.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
    isVisible,
  );

/**
 * Picks the best spatial neighbor in the given D-pad direction using
 * primary-axis distance plus penalized perpendicular offset.
 */
export const findSpatialCandidate = (
  currentRect: DOMRect,
  candidates: HTMLElement[],
  direction: DpadDirection,
  getRect: (el: HTMLElement) => DOMRect = (el) => el.getBoundingClientRect(),
): HTMLElement | null => {
  const cx = currentRect.left + currentRect.width / 2;
  const cy = currentRect.top + currentRect.height / 2;

  let best: HTMLElement | null = null;
  let bestScore = Infinity;

  for (const el of candidates) {
    const rect = getRect(el);
    if (rect.width <= 0 || rect.height <= 0) {
      continue;
    }
    const nx = rect.left + rect.width / 2;
    const ny = rect.top + rect.height / 2;

    let inDirection = false;
    let primary = 0;
    let perp = 0;
    let tie = 0;

    if (direction === 'right') {
      inDirection = nx > cx + 2;
      primary = Math.max(0, rect.left - currentRect.right);
      const overlaps =
        rect.bottom > currentRect.top && rect.top < currentRect.bottom;
      perp = overlaps
        ? 0
        : Math.min(
            Math.abs(rect.top - currentRect.bottom),
            Math.abs(currentRect.top - rect.bottom),
          );
      tie = Math.abs(ny - cy);
    } else if (direction === 'left') {
      inDirection = nx < cx - 2;
      primary = Math.max(0, currentRect.left - rect.right);
      const overlaps =
        rect.bottom > currentRect.top && rect.top < currentRect.bottom;
      perp = overlaps
        ? 0
        : Math.min(
            Math.abs(rect.top - currentRect.bottom),
            Math.abs(currentRect.top - rect.bottom),
          );
      tie = Math.abs(ny - cy);
    } else if (direction === 'down') {
      inDirection = ny > cy + 2;
      primary = Math.max(0, rect.top - currentRect.bottom);
      const overlaps =
        rect.right > currentRect.left && rect.left < currentRect.right;
      perp = overlaps
        ? 0
        : Math.min(
            Math.abs(rect.left - currentRect.right),
            Math.abs(currentRect.left - rect.right),
          );
      tie = Math.abs(nx - cx);
    } else {
      inDirection = ny < cy - 2;
      primary = Math.max(0, currentRect.top - rect.bottom);
      const overlaps =
        rect.right > currentRect.left && rect.left < currentRect.right;
      perp = overlaps
        ? 0
        : Math.min(
            Math.abs(rect.left - currentRect.right),
            Math.abs(currentRect.left - rect.right),
          );
      tie = Math.abs(nx - cx);
    }

    if (!inDirection) {
      continue;
    }

    const score = primary + perp * 2.5 + tie * 0.15;
    if (score < bestScore) {
      bestScore = score;
      best = el;
    }
  }

  return best;
};

const focusTarget = (target: HTMLElement): boolean => {
  target.focus();
  if (typeof target.scrollIntoView === 'function') {
    target.scrollIntoView({
      behavior: 'smooth',
      block: 'nearest',
      inline: 'nearest',
    });
  }
  return document.activeElement === target;
};

const focusSibling = (direction: 1 | -1): boolean => {
  const focusable = getFocusableElements();
  if (focusable.length === 0) {
    return false;
  }
  const active = document.activeElement;
  const index = active instanceof HTMLElement ? focusable.indexOf(active) : -1;
  const nextIndex =
    index === -1
      ? direction === 1
        ? 0
        : focusable.length - 1
      : index + direction;
  if (nextIndex < 0 || nextIndex >= focusable.length) {
    return false;
  }
  return focusTarget(focusable[nextIndex]);
};

const moveFocus = (direction: DpadDirection): boolean => {
  const focusable = getFocusableElements();
  if (focusable.length === 0) {
    return false;
  }

  const active = document.activeElement;
  if (active instanceof HTMLElement && active !== document.body) {
    const activeRect = active.getBoundingClientRect();
    if (activeRect.width > 0 && activeRect.height > 0) {
      const candidate = findSpatialCandidate(
        activeRect,
        focusable.filter((el) => el !== active),
        direction,
      );
      if (candidate) {
        return focusTarget(candidate);
      }
      if (
        (direction === 'up' || direction === 'down') &&
        !isAndroidTvRuntime()
      ) {
        return focusSibling(direction === 'down' ? 1 : -1);
      }
      return false;
    }
  }

  if (direction === 'up' || direction === 'left') {
    return focusSibling(-1);
  }
  return focusSibling(1);
};

const handleMediaKey = (key: string): boolean => {
  switch (key) {
    case 'MediaPlayPause':
    case 'Play':
    case 'Pause':
      playbackManager.toggle();
      return true;
    case 'MediaTrackNext':
      useQueueStore.getState().goToNext();
      return true;
    case 'MediaTrackPrevious':
      useQueueStore.getState().goToPrevious();
      return true;
    case 'MediaFastForward': {
      const sound = useSoundStore.getState();
      const target =
        sound.duration > 0
          ? Math.min(sound.duration, sound.seek + SEEK_STEP_SEC)
          : sound.seek + SEEK_STEP_SEC;
      sound.seekTo(target);
      return true;
    }
    case 'MediaRewind': {
      const sound = useSoundStore.getState();
      sound.seekTo(Math.max(0, sound.seek - SEEK_STEP_SEC));
      return true;
    }
    case 'AudioVolumeUp':
      void playbackSettings.setVolume(
        Math.min(1, playbackSettings.volume + VOLUME_STEP),
      );
      return true;
    case 'AudioVolumeDown':
      void playbackSettings.setVolume(
        Math.max(0, playbackSettings.volume - VOLUME_STEP),
      );
      return true;
    case 'AudioVolumeMute':
      void playbackSettings.setMuted(!playbackSettings.muted);
      return true;
    default:
      return false;
  }
};

export const KeypadNavigation: FC = () => {
  const enabled = isAndroidRuntime() || isAndroidTvRuntime();

  useEffect(() => {
    if (!enabled) {
      return;
    }

    const triggerBack = (): boolean => {
      const back = (window as unknown as { __NUCLEAR_BACK__?: () => boolean })
        .__NUCLEAR_BACK__;
      return Boolean(back?.());
    };

    const handleKeyDown = (event: KeyboardEvent): void => {
      if (
        event.defaultPrevented ||
        event.altKey ||
        event.ctrlKey ||
        event.metaKey
      ) {
        return;
      }

      if (handleMediaKey(event.key)) {
        event.preventDefault();
        return;
      }

      const target = event.target;
      if (target instanceof HTMLInputElement && target.type === 'range') {
        if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
          if (moveFocus(event.key === 'ArrowUp' ? 'up' : 'down')) {
            event.preventDefault();
          }
        }
        return;
      }

      if (
        target instanceof HTMLElement &&
        target.closest(TEXT_ENTRY_SELECTOR)
      ) {
        if (event.key === 'Escape') {
          if (!triggerBack()) {
            target.blur();
          }
          event.preventDefault();
          return;
        }
        if (
          event.key === 'ArrowDown' &&
          target instanceof HTMLInputElement &&
          moveFocus('down')
        ) {
          event.preventDefault();
        }
        return;
      }

      const arrowMap: Record<string, DpadDirection> = {
        ArrowUp: 'up',
        ArrowDown: 'down',
        ArrowLeft: 'left',
        ArrowRight: 'right',
      };
      const dir = arrowMap[event.key];
      if (dir) {
        if (moveFocus(dir)) {
          event.preventDefault();
        }
        return;
      }

      if (event.key === 'Enter' && target instanceof HTMLElement) {
        const tag = target.tagName;
        if (
          tag !== 'BUTTON' &&
          tag !== 'A' &&
          tag !== 'INPUT' &&
          tag !== 'SELECT' &&
          tag !== 'TEXTAREA' &&
          target.matches(
            '[role="button"], [role="tab"], [role="menuitem"], [role="option"]',
          )
        ) {
          event.preventDefault();
          target.click();
          return;
        }
      }

      if (event.key === 'Escape' || event.key === 'Backspace') {
        if (triggerBack()) {
          event.preventDefault();
        }
      }
    };

    window.addEventListener('keydown', handleKeyDown, true);
    return () => window.removeEventListener('keydown', handleKeyDown, true);
  }, [enabled]);

  return null;
};

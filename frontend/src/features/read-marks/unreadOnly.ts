/** The grids that carry the toggle; each remembers its own last state. */
export type UnreadView = 'explore';

const storageKey = (view: UnreadView) => `imagesearch.unreadOnly.${view}`;

const listeners = new Set<(view: UnreadView, enabled: boolean) => void>();

export const subscribeUnreadOnly = (listener: (view: UnreadView, enabled: boolean) => void) => {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
};

export const readSavedUnreadOnly = (view: UnreadView): boolean | undefined => {
  if (typeof window === 'undefined') return undefined;
  try {
    const stored = window.localStorage.getItem(storageKey(view));
    return stored === '1' ? true : stored === '0' ? false : undefined;
  } catch {
    return undefined;
  }
};

/**
 * Whether the Unread only filter was left on for this grid.
 *
 * Storage failures are swallowed on both sides: reading `window.localStorage`
 * throws SecurityError when the browser blocks site data, and `setItem` throws
 * QuotaExceededError when the origin is full. Neither is worth failing the
 * grid over — the filter just starts off and is not remembered this time.
 */
export const readUnreadOnly = (view: UnreadView): boolean => {
  return readSavedUnreadOnly(view) ?? false;
};

/** Returns false when the state could not be persisted. */
export const writeUnreadOnly = (view: UnreadView, enabled: boolean): boolean => {
  if (typeof window === 'undefined') return false;
  try {
    window.localStorage.setItem(storageKey(view), enabled ? '1' : '0');
  } catch {
    return false;
  }
  listeners.forEach((listener) => listener(view, enabled));
  return true;
};

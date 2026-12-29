import { isTauri } from '@tauri-apps/api/core';

import { API_BASE, apiFetch, handle, jsonHeaders } from '../apiHttp';
import { readClosedUpdateNotice, useUpdateNoticeStore } from '../features/app-update/updateNoticeStore';
import { readSavedVideoSound, type SavedVideoSound, subscribeVideoSound } from '../features/file-detail/videoVolume';
import type { GallerySort } from '../features/library/GalleryView';
import { readSavedUnreadOnly, subscribeUnreadOnly } from '../features/read-marks/unreadOnly';
import { type Appearance, parseAppearance, useAppearanceStore } from '../stores/appearanceStore';
import { readSavedGallerySort, useGalleryUiStore } from '../stores/galleryUiStore';

const TIPS = ['backup', 'matching', 'blacklist', 'sources', 'extra'] as const;
type Tip = (typeof TIPS)[number];
export type SetupPreference = Tip | 'first-launch';
type Setup = { firstLaunch?: number; closed: Tip[] };
type Snapshot = {
  appearance?: Appearance;
  setup?: Setup;
  gallerySort?: GallerySort;
  exploreUnread?: boolean;
  dismissedRelease?: string;
  videoSound?: SavedVideoSound;
};

const releaseVersion = (value: string | null): value is string =>
  value !== null && ((value.length <= 64 && /^v?\d+\.\d+\.\d+$/.test(value)) ||
    (/^build [1-9]\d{0,9}$/.test(value) && Number(value.slice(6)) <= 2147483647));

const appearanceOf = ({ mode, accent, quickActions, hiddenSections }: Appearance): Appearance =>
  ({ mode, accent, quickActions, hiddenSections });

function savedSetup(): Setup | undefined {
  const closed = TIPS.filter((tip) => window.localStorage.getItem(`gooncave:setup:${tip}`) === 'closed');
  const first = Number(window.localStorage.getItem('gooncave:setup:first-launch'));
  const firstLaunch = Number.isSafeInteger(first) && first > 0 && first <= Date.now() ? first : undefined;
  return closed.length || firstLaunch ? { closed, ...(firstLaunch ? { firstLaunch } : {}) } : undefined;
}

function savedAppearance(): Appearance | undefined {
  const raw = window.localStorage.getItem('gooncave:appearance');
  if (!raw) return undefined;
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch {
    return undefined;
  }
  if (!value || typeof value !== 'object') return undefined;
  const fields = value as Record<string, unknown>;
  if (!['light', 'dark', 'system'].includes(String(fields.mode)) &&
      typeof fields.accent !== 'string' && !Array.isArray(fields.hiddenSections) &&
      !(fields.quickActions && typeof fields.quickActions === 'object')) return undefined;
  return parseAppearance(raw);
}

export function createPreferencesSender(send: (snapshot: Snapshot) => Promise<void>) {
  let latest: Snapshot = {};
  let pending = false;
  let lastSent = '';
  const flush = async () => {
    if (pending) return;
    pending = true;
    try {
      while (JSON.stringify(latest) !== lastSent && Object.keys(latest).length) {
        const snapshot = latest;
        const key = JSON.stringify(snapshot);
        try {
          await send(snapshot);
          lastSent = key;
        } catch (error) {
          console.warn('Could not transfer device preferences', error);
          if (JSON.stringify(latest) === key) break;
        }
      }
    } finally {
      pending = false;
    }
  };
  return (snapshot: Snapshot) => {
    latest = snapshot;
    void flush();
  };
}

let updateSetup: ((name: SetupPreference, value: string) => void) | undefined;

export function noteSetupPreference(name: SetupPreference, value: string) {
  updateSetup?.(name, value);
}

export function installDevicePreferencesTransition() {
  if (!isTauri() && !/\bElectron\//.test(navigator.userAgent)) return;
  let snapshot: Snapshot = {};
  try {
    const appearance = savedAppearance();
    const setup = savedSetup();
    snapshot = { ...(appearance ? { appearance } : {}), ...(setup ? { setup } : {}) };
  } catch (error) {
    console.warn('Could not read device preferences for transfer', error);
  }
  const gallerySort = readSavedGallerySort();
  const exploreUnread = readSavedUnreadOnly('explore');
  const dismissedRelease = readClosedUpdateNotice();
  const videoSound = readSavedVideoSound();
  if (gallerySort) snapshot.gallerySort = gallerySort;
  if (exploreUnread !== undefined) snapshot.exploreUnread = exploreUnread;
  if (releaseVersion(dismissedRelease)) snapshot.dismissedRelease = dismissedRelease;
  if (videoSound) snapshot.videoSound = videoSound;
  const publish = createPreferencesSender(async (body) => {
    const response = await apiFetch(`${API_BASE}/device/preferences/transition`, {
      method: 'PUT', headers: jsonHeaders, body: JSON.stringify(body), keepalive: true
    });
    await handle<unknown>(response);
  });
  publish(snapshot);
  const unsubscribe = useAppearanceStore.subscribe((state, previous) => {
    const appearance = appearanceOf(state);
    if (JSON.stringify(appearance) === JSON.stringify(appearanceOf(previous))) return;
    snapshot = { ...snapshot, appearance };
    publish(snapshot);
  });
  const unsubscribeGallery = useGalleryUiStore.subscribe((state, previous) => {
    if (state.gallerySort === previous.gallerySort) return;
    snapshot = { ...snapshot, gallerySort: state.gallerySort };
    publish(snapshot);
  });
  const unsubscribeUnread = subscribeUnreadOnly((_view, enabled) => {
    snapshot = { ...snapshot, exploreUnread: enabled };
    publish(snapshot);
  });
  const unsubscribeNotice = useUpdateNoticeStore.subscribe((state, previous) => {
    if (state.closedVersion === previous.closedVersion || !releaseVersion(state.closedVersion)) return;
    snapshot = { ...snapshot, dismissedRelease: state.closedVersion };
    publish(snapshot);
  });
  const unsubscribeSound = subscribeVideoSound(({ volume, muted }) => {
    const videoSound: SavedVideoSound = { muted };
    if (Number.isFinite(volume) && volume >= 0 && volume <= 1) videoSound.volume = volume;
    snapshot = { ...snapshot, videoSound };
    publish(snapshot);
  });
  updateSetup = (name, value) => {
    const setup: Setup = { ...snapshot.setup, closed: [...(snapshot.setup?.closed ?? [])] };
    if (name === 'first-launch') {
      const firstLaunch = Number(value);
      if (!Number.isSafeInteger(firstLaunch) || firstLaunch <= 0) return;
      setup.firstLaunch = firstLaunch;
    } else if (value === 'closed' && !setup.closed.includes(name)) {
      setup.closed = TIPS.filter((tip) => tip === name || setup.closed.includes(tip));
    } else return;
    snapshot = { ...snapshot, setup };
    publish(snapshot);
  };
  const onSetup = updateSetup;
  const retry = () => {
    if (document.visibilityState === 'visible') publish(snapshot);
  };
  window.addEventListener('focus', retry);
  document.addEventListener('visibilitychange', retry);
  return () => {
    unsubscribe();
    unsubscribeGallery();
    unsubscribeUnread();
    unsubscribeNotice();
    unsubscribeSound();
    window.removeEventListener('focus', retry);
    document.removeEventListener('visibilitychange', retry);
    if (updateSetup === onSetup) updateSetup = undefined;
  };
}

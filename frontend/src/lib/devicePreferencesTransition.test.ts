// @vitest-environment happy-dom
import { afterEach, expect, it, vi } from 'vitest';

const platform = vi.hoisted(() => ({ tauri: true, fetch: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ isTauri: () => platform.tauri }));
vi.mock('../apiHttp', () => ({
  API_BASE: '/api', jsonHeaders: { 'Content-Type': 'application/json' },
  apiFetch: platform.fetch, handle: async (response: Response) => response.json()
}));

import { useUpdateNoticeStore } from '../features/app-update/updateNoticeStore';
import { writeVideoSound } from '../features/file-detail/videoVolume';
import { writeUnreadOnly } from '../features/read-marks/unreadOnly';
import { useAppearanceStore } from '../stores/appearanceStore';
import { useGalleryUiStore } from '../stores/galleryUiStore';

import {
  createPreferencesSender, installDevicePreferencesTransition, noteSetupPreference
} from './devicePreferencesTransition';

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
let stop: (() => void) | undefined;
afterEach(() => {
  stop?.();
  stop = undefined;
  localStorage.clear();
  platform.fetch.mockReset();
  platform.tauri = true;
  vi.restoreAllMocks();
});

it('sends only recognized device choices at startup and after changes', async () => {
  localStorage.setItem('gooncave:appearance', JSON.stringify({ mode: 'dark', accent: 'tint-3' }));
  localStorage.setItem('gooncave:setup:backup', 'closed');
  localStorage.setItem('gooncave:setup:first-launch', '123456');
  localStorage.setItem('gooncave.appLock', '1');
  localStorage.setItem('unrelated', 'private');
  platform.fetch.mockImplementation(async () => new Response('{"ok":true}'));
  stop = installDevicePreferencesTransition();
  await tick();
  const [url, init] = platform.fetch.mock.calls[0];
  expect(url).toBe('/api/device/preferences/transition');
  expect(init.method).toBe('PUT');
  const initial = JSON.parse(init.body);
  expect(initial.appearance.mode).toBe('dark');
  expect(initial.setup).toEqual({ firstLaunch: 123456, closed: ['backup'] });
  expect(Object.keys(initial).sort()).toEqual(['appearance', 'setup']);
  noteSetupPreference('matching', 'closed');
  useAppearanceStore.getState().setMode('light');
  await tick();
  const final = JSON.parse(platform.fetch.mock.calls.at(-1)![1].body);
  expect(final.appearance.mode).toBe('light');
  expect(final.setup.closed).toEqual(['backup', 'matching']);
});

it('does not send defaults or run in a browser', async () => {
  platform.fetch.mockResolvedValue(new Response('{"ok":true}'));
  stop = installDevicePreferencesTransition();
  await tick();
  expect(platform.fetch).not.toHaveBeenCalled();
  stop?.();
  platform.tauri = false;
  localStorage.setItem('gooncave:setup:extra', 'closed');
  stop = installDevicePreferencesTransition();
  await tick();
  expect(platform.fetch).not.toHaveBeenCalled();
});

it('serializes requests and sends the latest snapshot after an in-flight request', async () => {
  let release!: () => void;
  const first = new Promise<void>((resolve) => { release = resolve; });
  const send = vi.fn().mockReturnValueOnce(first).mockResolvedValue(undefined);
  const publish = createPreferencesSender(send);
  publish({ setup: { closed: ['backup'] } });
  publish({ setup: { closed: ['matching'] } });
  publish({ setup: { closed: ['extra'] } });
  expect(send).toHaveBeenCalledTimes(1);
  release();
  await tick();
  expect(send).toHaveBeenCalledTimes(2);
  expect(send).toHaveBeenLastCalledWith({ setup: { closed: ['extra'] } });
});

it.each(['{', '{}', 'null'])('keeps setup when the saved appearance is unusable (%s)', async (saved) => {
  localStorage.setItem('gooncave:appearance', saved);
  localStorage.setItem('gooncave:setup:extra', 'closed');
  platform.fetch.mockResolvedValue(new Response('{"ok":true}'));
  stop = installDevicePreferencesTransition();
  await tick();
  expect(JSON.parse(platform.fetch.mock.calls[0][1].body)).toEqual({ setup: { closed: ['extra'] } });
});

it('retries a failed transfer on focus without looping or resending successful data', async () => {
  vi.spyOn(console, 'warn').mockImplementation(() => undefined);
  localStorage.setItem('gooncave:setup:extra', 'closed');
  platform.fetch.mockRejectedValueOnce(new Error('Unavailable'))
    .mockImplementation(async () => new Response('{"ok":true}'));
  stop = installDevicePreferencesTransition();
  await tick();
  expect(platform.fetch).toHaveBeenCalledTimes(1);
  window.dispatchEvent(new Event('focus'));
  await tick();
  expect(platform.fetch).toHaveBeenCalledTimes(2);
  expect(platform.fetch.mock.calls[1][1].keepalive).toBe(true);
  window.dispatchEvent(new Event('focus'));
  await tick();
  expect(platform.fetch).toHaveBeenCalledTimes(2);
});

it('sends a first launch timestamp and ignores invalid or repeated choices', async () => {
  platform.fetch.mockImplementation(async () => new Response('{"ok":true}'));
  stop = installDevicePreferencesTransition();
  noteSetupPreference('first-launch', 'invalid');
  noteSetupPreference('backup', 'not closed');
  expect(platform.fetch).not.toHaveBeenCalled();
  noteSetupPreference('first-launch', '123456');
  await tick();
  expect(JSON.parse(platform.fetch.mock.calls[0][1].body)).toEqual({ setup: { firstLaunch: 123456, closed: [] } });
  noteSetupPreference('backup', 'closed');
  await tick();
  noteSetupPreference('backup', 'closed');
  await tick();
  expect(platform.fetch).toHaveBeenCalledTimes(2);
});

it('does not send defaults when storage is blocked or only system colors change', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
  const getItem = vi.spyOn(window.localStorage, 'getItem').mockImplementation(() => { throw new Error('Blocked'); });
  stop = installDevicePreferencesTransition();
  useAppearanceStore.setState({ systemDark: !useAppearanceStore.getState().systemDark });
  await tick();
  expect(warn).toHaveBeenCalled();
  expect(platform.fetch).not.toHaveBeenCalled();
  getItem.mockRestore();
});

it('transfers saved sort, unread and exact release versions and follows their stores', async () => {
  localStorage.setItem('imagesearch.gallerySort', 'random');
  localStorage.setItem('imagesearch.unreadOnly.explore', '0');
  localStorage.setItem('gooncave:update-notice-closed', 'v1.2.3');
  platform.fetch.mockImplementation(async () => new Response('{"ok":true}'));
  stop = installDevicePreferencesTransition();
  await tick();
  expect(JSON.parse(platform.fetch.mock.calls[0][1].body)).toEqual({
    gallerySort: 'random', exploreUnread: false, dismissedRelease: 'v1.2.3'
  });
  const gallery = useGalleryUiStore.getState();
  gallery.setGalleryRandomSeed('private-session-seed');
  gallery.setGalleryTagQuery('private search');
  useUpdateNoticeStore.getState().setNotesOpen(true);
  await tick();
  expect(platform.fetch).toHaveBeenCalledTimes(1);
  gallery.setGallerySort('mtime_asc');
  writeUnreadOnly('explore', true);
  useUpdateNoticeStore.getState().close('2.3.4');
  await tick();
  expect(JSON.parse(platform.fetch.mock.calls.at(-1)![1].body)).toEqual({
    gallerySort: 'mtime_asc', exploreUnread: true, dismissedRelease: '2.3.4'
  });
  stop?.();
  const calls = platform.fetch.mock.calls.length;
  writeUnreadOnly('explore', false);
  gallery.setGallerySort('rated');
  useUpdateNoticeStore.getState().close('3.4.5');
  await tick();
  expect(platform.fetch).toHaveBeenCalledTimes(calls);
});

it('ignores malformed stored choices and non-release notice values', async () => {
  localStorage.setItem('imagesearch.gallerySort', 'unknown');
  localStorage.setItem('imagesearch.unreadOnly.explore', 'true');
  localStorage.setItem('gooncave:update-notice-closed', 'nightly');
  platform.fetch.mockImplementation(async () => new Response('{"ok":true}'));
  stop = installDevicePreferencesTransition();
  useUpdateNoticeStore.getState().close('v1.2.3-beta');
  await tick();
  expect(platform.fetch).not.toHaveBeenCalled();
});

it('transfers video sound independently and follows changes including zero and false', async () => {
  localStorage.setItem('imagesearch.videoVolume', '0');
  localStorage.setItem('imagesearch.videoMuted', 'invalid');
  localStorage.setItem('gooncave:update-notice-closed', 'build 123');
  platform.fetch.mockImplementation(async () => new Response('{"ok":true}'));
  stop = installDevicePreferencesTransition();
  await tick();
  expect(JSON.parse(platform.fetch.mock.calls[0][1].body)).toEqual({
    videoSound: { volume: 0 }, dismissedRelease: 'build 123'
  });
  writeVideoSound({ volume: 0.35, muted: true });
  await tick();
  expect(JSON.parse(platform.fetch.mock.calls.at(-1)![1].body).videoSound).toEqual({ volume: 0.35, muted: true });
  writeVideoSound({ volume: 0, muted: false });
  await tick();
  expect(JSON.parse(platform.fetch.mock.calls.at(-1)![1].body).videoSound).toEqual({ volume: 0, muted: false });
  stop?.();
  const calls = platform.fetch.mock.calls.length;
  writeVideoSound({ volume: 1, muted: false });
  await tick();
  expect(platform.fetch).toHaveBeenCalledTimes(calls);
});

it('accepts a saved mute without volume and rejects invalid Play builds', async () => {
  localStorage.setItem('imagesearch.videoVolume', 'NaN');
  localStorage.setItem('imagesearch.videoMuted', '0');
  localStorage.setItem('gooncave:update-notice-closed', 'build 2147483648');
  platform.fetch.mockImplementation(async () => new Response('{"ok":true}'));
  stop = installDevicePreferencesTransition();
  await tick();
  expect(JSON.parse(platform.fetch.mock.calls[0][1].body)).toEqual({ videoSound: { muted: false } });
  useUpdateNoticeStore.getState().close('build 2147483647');
  await tick();
  expect(JSON.parse(platform.fetch.mock.calls.at(-1)![1].body).dismissedRelease).toBe('build 2147483647');
  const calls = platform.fetch.mock.calls.length;
  for (const invalid of ['build 0', 'build -1', 'build 01', 'build 1.2']) {
    useUpdateNoticeStore.getState().close(invalid);
  }
  await tick();
  expect(platform.fetch).toHaveBeenCalledTimes(calls);
});

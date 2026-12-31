// @vitest-environment happy-dom

import { createMemoryHistory, type AnyRouter } from '@tanstack/react-router';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { keepPlace, resumeApp } from './resumeApp';

import { api } from '@/api';
import { galleryPlace } from '@/features/library/galleryResume';
import { RESUME_WITHIN_MS, resumedEntry } from '@/lib/resume';

const platform = vi.hoisted(() => ({ phone: true }));
vi.mock('lus-design/helpers/lib/platform', async (original) => ({
  ...(await original<object>()),
  isIos: () => platform.phone,
  isAndroidApp: () => false
}));

beforeEach(() => {
  platform.phone = true;
  history.replaceState(null, '', '/');
});
afterEach(() => vi.restoreAllMocks());

const place = (savedAt: number) => ({
  savedAt,
  href: '/app/gallery?fileId=a&fs=true',
  list: null,
  explore: null,
  gallery: galleryPlace()
});
const start = async () => {
  const memory = createMemoryHistory({ initialEntries: ['/'] });
  await resumeApp({ history: memory } as unknown as AnyRouter);
  return memory;
};

it('starts on the open file with its list under it', async () => {
  vi.spyOn(api, 'resumePlace').mockResolvedValue(place(Date.now()));
  const memory = await start();
  expect(memory.location.href).toBe('/app/gallery?fileId=a');
  expect(resumedEntry('a')).toBe(true);
  memory.back();
  expect(memory.location.href).toBe('/app/gallery');
});

it('starts as usual without a recent place, when it cannot be read, and on a desktop', async () => {
  const read = vi.spyOn(api, 'resumePlace').mockResolvedValue(place(Date.now() - RESUME_WITHIN_MS - 1000));
  expect((await start()).location.href).toBe('/');
  read.mockRejectedValue(new Error('down'));
  expect((await start()).location.href).toBe('/');
  read.mockClear();
  platform.phone = false;
  expect((await start()).location.href).toBe('/');
  expect(read).not.toHaveBeenCalled();
});

it('keeps the page when the phone hides the app, and not on a desktop', () => {
  const save = vi.spyOn(api, 'saveResumePlace').mockResolvedValue(undefined);
  vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
  history.replaceState(null, '', '/app/settings/sync');
  const stop = keepPlace();
  document.dispatchEvent(new Event('visibilitychange'));
  expect(save).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ href: '/app/settings/sync', list: null }));
  stop();
  platform.phone = false;
  keepPlace();
  document.dispatchEvent(new Event('visibilitychange'));
  expect(save).toHaveBeenCalledOnce();
});

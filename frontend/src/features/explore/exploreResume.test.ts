import { afterEach, expect, it, vi } from 'vitest';

import { explorePlace, listToSave, offerExploreResults, resumeExplore, savedList, saveExploreList } from './exploreResume';
import { readExploreQuery, readExploreSnapshot, writeExploreSnapshot, type ExploreSnapshot } from './exploreSnapshot';

import { api, type ExplorePost } from '@/api';
import { RESUME_MAX_POSTS, type SavedPlace } from '@/lib/resume';

vi.mock('lus-design/helpers/lib/platform', async (original) => ({
  ...(await original<object>()),
  isIos: () => true
}));

afterEach(() => {
  writeExploreSnapshot(null);
  vi.restoreAllMocks();
});

const post = (remoteId: string) => ({ siteId: 's', remoteId, tags: [] }) as unknown as ExplorePost;
const snapshot = (posts: ExplorePost[]): ExploreSnapshot => ({
  key: 'key',
  isHistory: false,
  posts,
  siteErrors: [],
  hasMore: true,
  streams: new Map([
    ['s', { buffer: [{ post: post('3'), rank: 2 }], page: 4, lastRank: Number.POSITIVE_INFINITY, exhausted: false }]
  ]),
  subscriptionCursor: 'next',
  subscriptionNewestAt: 5,
  subscriptions: { key: 'k', caughtUp: true },
  seen: { keys: new Set(['s:1', 's:hidden']) },
  scrollY: 0
});
/** As the core returns it: through JSON. */
const kept = (list: unknown): unknown => JSON.parse(JSON.stringify(list));

const query = {
  tagInput: 'cat',
  tagQuery: 'cat',
  sort: 'new' as const,
  popularWindow: 'day' as const,
  popularDate: '2026-12-02',
  disabledSiteIds: []
};
const place = (key: string) =>
  ({
    explore: { key, query },
    list: { scrollY: 900, anchorId: 's:1', viewportTop: 40 }
  }) as unknown as SavedPlace;

it('brings a list back through JSON, with where each site had got to', () => {
  const list = savedList(kept(listToSave(snapshot([post('1')]))));
  expect({ ...list, scrollY: 0 }).toEqual(snapshot([post('1')]));
});

it('does not keep an empty list or one past the limit', () => {
  expect(listToSave(snapshot([]))).toBeNull();
  const many = Array.from({ length: RESUME_MAX_POSTS + 1 }, (_, index) => post(String(index)));
  expect(listToSave(snapshot(many))).toBeNull();
  expect(listToSave(snapshot(many.slice(1)))).not.toBeNull();
});

it('opens Explore on the kept list at the tile that was on screen', () => {
  resumeExplore(place('key'), kept(listToSave(snapshot([post('1')]))));
  expect(readExploreQuery()).toEqual(query);
  expect(readExploreSnapshot('key')).toMatchObject({
    posts: [post('1')],
    scrollY: 900,
    anchor: { anchorId: 's:1', viewportTop: 40 }
  });
});

it('opens only the search when the kept list answers another one or is damaged', () => {
  resumeExplore(place('other'), kept(listToSave(snapshot([post('1')]))));
  expect(readExploreSnapshot('other')).toBeNull();
  resumeExplore(place('key'), { key: 'key', posts: 'broken' });
  expect(readExploreSnapshot('key')).toBeNull();
  expect(readExploreQuery()).toEqual(query);
});

it('hands each list to the core once, and again after one was not kept', async () => {
  vi.spyOn(api, 'reportWindowError').mockResolvedValue(undefined);
  const save = vi.spyOn(api, 'saveResumeList').mockRejectedValueOnce(new Error('down')).mockResolvedValue(undefined);
  let shown = snapshot([post('1')]);
  const stop = offerExploreResults(() => ({ snapshot: shown, query }));
  saveExploreList();
  await vi.waitFor(() => {
    saveExploreList();
    expect(save).toHaveBeenCalledTimes(2);
  });
  saveExploreList();
  shown = snapshot([post('1'), post('2')]);
  saveExploreList();
  await vi.waitFor(() => expect(save).toHaveBeenCalledTimes(3));
  expect(save).toHaveBeenLastCalledWith(listToSave(shown));
  expect(explorePlace()).toEqual({ key: 'key', query });

  stop();
  shown = snapshot([post('3')]);
  saveExploreList();
  expect(explorePlace()).toBeNull();
  await Promise.resolve();
  expect(save).toHaveBeenCalledTimes(3);
});

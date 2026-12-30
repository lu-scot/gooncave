import { describe, expect, it } from 'vitest';

import {
  exploreSearchKey,
  readExploreQuery,
  readExploreSnapshot,
  rememberExploreQuery,
  whyNoSnapshot,
  writeExploreSnapshot,
  type ExploreSnapshot
} from './exploreSnapshot';

describe('Explore snapshot', () => {
  it('preserves the Subscribed cursor with the cards and scroll position', () => {
    const saved: ExploreSnapshot = {
      key: 'subscribed-search',
      posts: [],
      siteErrors: [],
      hasMore: true,
      streams: new Map(),
      subscriptionCursor: 'next-page',
      subscriptionNewestAt: 1_800_000_000,
      seen: { keys: new Set() },
      scrollY: 640
    };

    writeExploreSnapshot(saved);

    expect(readExploreSnapshot('subscribed-search')).toMatchObject({
      subscriptionCursor: 'next-page',
      subscriptionNewestAt: 1_800_000_000,
      scrollY: 640
    });
    expect(readExploreSnapshot('different-search')).toBeNull();
  });

  it('resumes the last search even when no results were kept for it', () => {
    writeExploreSnapshot({
      key: 'new-search',
      posts: [],
      siteErrors: [],
      hasMore: false,
      streams: new Map(),
      subscriptionCursor: null,
      subscriptionNewestAt: null,
      seen: { keys: new Set() },
      scrollY: 0
    });
    rememberExploreQuery({
      tagInput: '',
      tagQuery: '',
      sort: 'popular',
      popularWindow: 'week',
      popularDate: '2026-09-16',
      disabledSiteIds: []
    });

    expect(readExploreQuery()).toMatchObject({ sort: 'popular', popularWindow: 'week' });
  });
});

describe('exploreSearchKey', () => {
  const search = {
    tagQuery: 'cat',
    sort: 'new' as const,
    popularWindow: 'day' as const,
    popularDate: '2026-12-02',
    activeSiteKey: 'a,b',
    unreadOnly: false,
    stackDuplicates: true,
    favoriteEveryMatchedCopy: false,
    historyTags: 'dog',
    historyPeriod: 'week' as const
  };

  it('changes with every setting a reload depends on', () => {
    const key = exploreSearchKey(search);
    for (const changed of [
      { tagQuery: 'fox' },
      { activeSiteKey: 'a' },
      { unreadOnly: true },
      { stackDuplicates: false },
      { favoriteEveryMatchedCopy: true }
    ]) {
      expect(exploreSearchKey({ ...search, ...changed })).not.toBe(key);
    }
  });

  it('counts the History filters only for History', () => {
    expect(exploreSearchKey({ ...search, historyTags: 'other' })).toBe(exploreSearchKey(search));
    const history = { ...search, sort: 'history' as const };
    expect(exploreSearchKey({ ...history, historyTags: 'other' })).not.toBe(exploreSearchKey(history));
    expect(exploreSearchKey({ ...history, historyPeriod: 'all' })).not.toBe(exploreSearchKey(history));
  });

  it('names what differs from the saved results, never the search itself', () => {
    const key = (tagQuery: string, activeSiteKey = 'e621') =>
      exploreSearchKey({
        tagQuery, sort: 'subscribed', popularWindow: 'day', popularDate: '',
        activeSiteKey, unreadOnly: false, stackDuplicates: true,
        favoriteEveryMatchedCopy: false, historyTags: '', historyPeriod: 'day'
      });
    writeExploreSnapshot(null);
    expect(whyNoSnapshot(key('secret_tag'))).toBe('no results were saved');
    writeExploreSnapshot({
      key: key('secret_tag'), posts: [], siteErrors: [], hasMore: false, streams: new Map(),
      subscriptionCursor: null, subscriptionNewestAt: null, seen: { keys: new Set() }, scrollY: 0
    });
    expect(whyNoSnapshot(key('secret_tag'))).toBeNull();
    const why = whyNoSnapshot(key('other_tag', 'e621,furaffinity'));
    expect(why).toBe('the saved results answer another search (search, sites)');
    expect(why).not.toMatch(/other_tag|secret_tag|furaffinity/);
  });
});

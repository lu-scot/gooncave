import { expect, it } from 'vitest';

import { historyUnder, recentPlace, RESUME_WITHIN_MS } from './resume';

const place = {
  savedAt: 1_000,
  href: '/app/gallery',
  list: null,
  explore: null,
  gallery: {
    sort: 'mtime_desc',
    filters: { photos: true, videos: true, downloaded: false },
    randomSeed: 's',
    tagInput: '',
    tagQuery: '',
    anchor: null
  }
};

it('reopens a place for 12 hours, and never one from the future', () => {
  expect(recentPlace(place, 1_000 + RESUME_WITHIN_MS)).toEqual(place);
  expect(recentPlace(place, 1_001 + RESUME_WITHIN_MS)).toBeNull();
  expect(recentPlace(place, 999)).toBeNull();
});

it('refuses a place it cannot read or that leaves the app', () => {
  expect(recentPlace(null, 1_000)).toBeNull();
  expect(recentPlace({ ...place, gallery: undefined }, 1_000)).toBeNull();
  expect(recentPlace({ ...place, href: 'https://example.com/app/' }, 1_000)).toBeNull();
});

it('puts the list under an open file or post, so Back returns to it', () => {
  expect(historyUnder('/app/gallery')).toEqual(['/app/gallery']);
  expect(historyUnder('/app/gallery?fileId=a&fs=true')).toEqual(['/app/gallery', '/app/gallery?fileId=a']);
  expect(historyUnder('/app/explore?feed=subscribed&post=x')).toEqual([
    '/app/gallery',
    '/app/explore?feed=subscribed',
    '/app/explore?feed=subscribed&post=x'
  ]);
});

it('puts the parents of a settings page under it', () => {
  expect(historyUnder('/app/settings/sync')).toEqual(['/app/gallery', '/app/settings', '/app/settings/sync']);
});

// @vitest-environment happy-dom

import { afterEach, expect, it } from 'vitest';

import { forgetResumedAnchor, galleryPlace, offerGalleryAnchor, resumedAnchor, resumeGallery } from './galleryResume';

import { RESUME_MAX_POSTS } from '@/lib/resume';
import { useGalleryUiStore } from '@/stores/galleryUiStore';

afterEach(forgetResumedAnchor);

const ids = (count: number) => Array.from({ length: count }, (_, index) => `f${index}`);

it('keeps the search and the files around the first one on screen', () => {
  useGalleryUiStore.setState({ gallerySort: 'random', galleryRandomSeed: 'seed', galleryTagQuery: 'cat' });
  const stop = offerGalleryAnchor(() => ({ after: ids(80), before: ids(80), viewportTop: 120 }));
  const place = galleryPlace();
  expect(place).toMatchObject({ sort: 'random', randomSeed: 'seed', tagQuery: 'cat' });
  expect(place.anchor).toEqual({ after: ids(50), before: ids(50), viewportTop: 120 });
  stop();
  expect(galleryPlace().anchor).toBeNull();
});

it('keeps no file to look for past the limit', () => {
  const stop = offerGalleryAnchor(() => ({ after: ['a'], before: ids(RESUME_MAX_POSTS), viewportTop: 0 }));
  expect(galleryPlace().anchor).toBeNull();
  stop();
});

it('reopens the search everywhere and the file only on the Library page', () => {
  const gallery = {
    ...galleryPlace(),
    tagQuery: 'dog',
    anchor: { after: ['a'], before: [], viewportTop: 10 }
  };
  resumeGallery(gallery, false);
  expect(useGalleryUiStore.getState().galleryTagQuery).toBe('dog');
  expect(resumedAnchor()).toBeNull();
  resumeGallery(gallery, true);
  expect(resumedAnchor()).toEqual(gallery.anchor);
});

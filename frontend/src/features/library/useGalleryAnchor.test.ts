// @vitest-environment happy-dom

import type { VirtualItem, Virtualizer } from '@tanstack/react-virtual';
import type { GalleryStack } from 'lus-design/helpers/features/library/galleryDuplicateStacks';
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';

import { galleryPlace, resumedAnchor, resumeGallery } from './galleryResume';
import { findAnchorTile, takeGalleryAnchor, useGalleryAnchor } from './useGalleryAnchor';

import * as windowScroll from '@/features/shell/windowScroll';

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

const stack = (...ids: string[]) => {
  const members = ids.map((id) => ({ id }));
  return { anchor: members[0], members } as unknown as GalleryStack;
};
const item = (index: number, start: number, end: number) => ({ index, start, end }) as VirtualItem;

const stacks = [stack('a'), stack('b', 'b-copy'), stack('c'), stack('d')];
const items = [item(0, 100, 300), item(1, 310, 510), item(2, 520, 720), item(3, 730, 930)];

it('anchors to the first tile whole on screen, keeping its height in the window', () => {
  expect(takeGalleryAnchor(stacks, items, items, 400, 100, null)).toEqual({
    after: ['c', 'd'],
    before: ['b', 'b-copy', 'a'],
    viewportTop: 120
  });
});

it('falls back to a tile taller than the screen, cut by its top edge', () => {
  expect(takeGalleryAnchor(stacks, [item(0, 100, 3000)], items, 400, 100, null)?.viewportTop).toBe(-300);
});

it('has no anchor for a reader still at the top of the list', () => {
  expect(takeGalleryAnchor(stacks, items, items, 100, 100, null)).toBeNull();
});

it('anchors to the open file, also from the top of the list', () => {
  expect(takeGalleryAnchor(stacks, items, items, 100, 100, 'b')).toEqual({
    after: ['b', 'b-copy', 'c', 'd'],
    before: ['a'],
    viewportTop: 210
  });
});

it('keeps an open file far from where the list was left on screen', () => {
  expect(takeGalleryAnchor(stacks, items, items, 800, 100, 'a')?.viewportTop).toBe(0);
  expect(takeGalleryAnchor(stacks, items, items, 100, 100, 'd')?.viewportTop).toBe(window.innerHeight / 2);
});

it('finds the first listed file the new list holds, also as a copy in a stack', () => {
  const left = [stack('z'), stack('d'), stack('c-other', 'c')];
  expect(findAnchorTile(left, ['c', 'd'])).toBe(2);
  expect(findAnchorTile(left, ['gone', 'd'])).toBe(1);
  expect(findAnchorTile(left, ['gone'])).toBe(-1);
});

it('a reopened Library goes to its file only once the tiles have their final places', () => {
  const seed = vi.spyOn(windowScroll, 'seedListPlace');
  resumeGallery({ ...galleryPlace(), anchor: { after: ['c'], before: [], viewportTop: 20 } }, true);
  const virtualizer = { measurementsCache: items, getVirtualItems: () => items, scrollOffset: 0 } as unknown as Virtualizer<Window, Element>;
  function Grid({ laidOut }: { laidOut: boolean }) {
    useGalleryAnchor({
      virtualizer, stacks, scrollMargin: 100, openFileId: null, location: undefined, filesLocation: undefined,
      hasMore: false, onLoadMore: undefined, laidOut, masonryElement: { current: null }
    });
    return null;
  }
  const root = createRoot(document.createElement('div'));
  act(() => root.render(createElement(Grid, { laidOut: false })));
  expect(seed).not.toHaveBeenCalled();
  // Closed again before it got there: the file is still the place.
  expect(galleryPlace().anchor?.after).toEqual(['c']);
  act(() => root.render(createElement(Grid, { laidOut: true })));
  expect(seed).toHaveBeenCalledExactlyOnceWith(windowScroll.GALLERY_SCROLL_KEY, 500);
  expect(resumedAnchor()).toBeNull();
  act(() => root.unmount());
});

it('a reader who scrolls on the way to the file stays where they are, but not by unlocking the app', () => {
  const seed = vi.spyOn(windowScroll, 'seedListPlace').mockClear();
  resumeGallery({ ...galleryPlace(), anchor: { after: ['c'], before: [], viewportTop: 20 } }, true);
  const virtualizer = { measurementsCache: items, getVirtualItems: () => items, scrollOffset: 0 } as unknown as Virtualizer<Window, Element>;
  const masonry = document.createElement('div');
  vi.spyOn(masonry, 'getClientRects').mockReturnValue([{}] as unknown as DOMRectList);
  function Grid({ laidOut }: { laidOut: boolean }) {
    useGalleryAnchor({
      virtualizer, stacks, scrollMargin: 100, openFileId: null, location: undefined, filesLocation: undefined,
      hasMore: false, onLoadMore: undefined, laidOut, masonryElement: { current: masonry }
    });
    return null;
  }
  const root = createRoot(document.createElement('div'));
  act(() => root.render(createElement(Grid, { laidOut: false })));
  const lock = document.createElement('div');
  lock.className = 'app-lock';
  document.body.append(lock);
  lock.dispatchEvent(new Event('touchstart', { bubbles: true }));
  expect(resumedAnchor()?.after).toEqual(['c']);
  document.body.dispatchEvent(new Event('touchstart', { bubbles: true }));
  expect(resumedAnchor()).toBeNull();
  act(() => root.render(createElement(Grid, { laidOut: true })));
  expect(seed).not.toHaveBeenCalled();
  act(() => root.unmount());
  lock.remove();
});

// @vitest-environment happy-dom
import { act, type ComponentProps } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, expect, it, vi } from 'vitest';

import { AppMenu } from './AppMenu';

import { useExploreUiStore } from '@/stores/exploreUiStore';
import { useGalleryUiStore } from '@/stores/galleryUiStore';

const route = { pathname: '/app/gallery', search: {} };
vi.mock('@tanstack/react-router', () => ({
  useLocation: () => route,
  Link: ({ children, onClick }: ComponentProps<'a'>) => <a onClick={onClick}>{children}</a>
}));
vi.mock('./SetupTip', () => ({ ExtraTip: () => null }));
vi.mock('@/features/app-update/UpdateCard', () => ({ UpdateCard: () => null }));
vi.mock('@/hooks/appUpdate', () => ({ useAppUpdate: () => ({ data: { newer: true } }) }));

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
let root: ReturnType<typeof createRoot>;
afterEach(() => {
  act(() => root.unmount());
  document.body.replaceChildren();
});

it.each([
  ['/app/gallery', 'Library', false, '', 'dog'],
  ['/app/gallery', 'Library', true, 'cat', 'dog'],
  ['/app/explore', 'Explore', false, 'cat', ''],
  ['/app/settings', 'Settings', false, 'cat', 'dog']
] as const)('keeps searches scoped to %s on %s reselect (detail open %s)', (path, label, detail, gallery, explore) => {
  route.pathname = path;
  useGalleryUiStore.setState({ galleryTagInput: 'cat', galleryTagQuery: 'cat' });
  useExploreUiStore.setState({ pendingSearch: 'dog' });
  const host = document.body.appendChild(document.createElement('div'));
  root = createRoot(host);
  act(() => root.render(<AppMenu detailOpen={detail} />));
  const link = [...host.querySelectorAll('a')].find(a => a.textContent?.startsWith(label));
  expect(link).toBeDefined();
  act(() => link?.click());
  expect(useGalleryUiStore.getState()).toMatchObject({ galleryTagInput: gallery, galleryTagQuery: gallery });
  expect(useExploreUiStore.getState().pendingSearch).toBe(explore);
});

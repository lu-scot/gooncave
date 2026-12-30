// @vitest-environment happy-dom
import { QueryClientProvider } from '@tanstack/react-query';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { AppShell } from './AppShell';

import { createQueryClient } from '@/lib/query-client';

vi.mock('./Welcome', () => ({ Welcome: () => <p>The open library</p> }));

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

const profile = {
  user: {
    id: 'device-owner', username: 'device-owner', libraryRoot: '/library',
    createdAt: '2026-01-01', updatedAt: '2026-01-01', lastLoginAt: null, capabilities: { library: true, boorus: true }
  }
};
/** What the web view answers while iOS holds the socket of the library's server. */
const noServer = () => Promise.reject(new TypeError('Load failed'));

let host: HTMLDivElement;
let root: Root;
let fetch: ReturnType<typeof vi.fn>;

const wait = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });

beforeEach(() => {
  vi.useFakeTimers();
  fetch = vi.fn(async () => Response.json(profile));
  vi.stubGlobal('fetch', fetch);
  host = document.body.appendChild(document.createElement('div'));
  root = createRoot(host);
});

afterEach(() => {
  act(() => root.unmount());
  host.remove();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const open = async () => {
  act(() => root.render(<QueryClientProvider client={createQueryClient()}><AppShell /></QueryClientProvider>));
  await wait(1);
};

it('keeps the library open when its server does not answer on return from the background', async () => {
  await open();
  expect(host.textContent).toBe('The open library');
  const asked = fetch.mock.calls.length;
  fetch.mockImplementation(noServer);
  act(() => { document.dispatchEvent(new Event('visibilitychange', { bubbles: true })); });
  await wait(60_000);
  expect(fetch.mock.calls.length).toBeGreaterThan(asked);
  expect(host.textContent).toBe('The open library');
});

it('opens the library once its server starts, instead of an error', async () => {
  fetch.mockImplementationOnce(noServer);
  await open();
  await wait(2_000);
  expect(host.textContent).toBe('The open library');
});

it('says the library is unavailable when its server never answers', async () => {
  fetch.mockImplementation(noServer);
  await open();
  await wait(60_000);
  expect(host.querySelector('[role=alert]')?.textContent).toContain('Load failed');
});

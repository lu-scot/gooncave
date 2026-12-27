// @vitest-environment happy-dom
import { afterEach, expect, it, vi } from 'vitest';

import { installAndroidBack } from './androidBack';

const back = () => window.dispatchEvent(new Event('gooncave-back', { cancelable: true }));

afterEach(() => {
  document.body.replaceChildren();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it('dismisses a dialog before following a pool link and ignores the outgoing page', () => {
  document.body.innerHTML = '<div inert><a data-android-back></a></div><a data-android-back href="/app/gallery"></a><div role="dialog"></div>';
  const link = document.querySelectorAll('a')[1];
  const click = vi.spyOn(link, 'click').mockImplementation(() => undefined);
  const dialog = document.querySelector('div[role]')!;
  const escape = vi.fn();
  dialog.addEventListener('keydown', escape);
  const stop = installAndroidBack();
  expect(back()).toBe(false);
  expect(escape).toHaveBeenCalledWith(expect.objectContaining({ key: 'Escape' }));
  expect(click).not.toHaveBeenCalled();
  dialog.remove();
  expect(back()).toBe(false);
  expect(click).toHaveBeenCalledOnce();
  stop();
  expect(back()).toBe(true);
});

it('cancels the visible code sheet and leaves a mandatory lock in place', () => {
  document.body.innerHTML = '<div inert role="dialog"></div><div class="app-lock" role="dialog"><button class="app-lock-cancel"></button></div>';
  const cancel = document.querySelector('button')!;
  const click = vi.spyOn(cancel, 'click');
  const stop = installAndroidBack();
  expect(back()).toBe(false);
  expect(click).toHaveBeenCalledOnce();
  cancel.remove();
  expect(back()).toBe(false);
  expect(click).toHaveBeenCalledOnce();
  stop();
});

it('pops intermediate add steps to the nearest Accounts entry', () => {
  const link = document.body.appendChild(document.createElement('a'));
  link.dataset.androidBack = '';
  link.href = '/app/settings/accounts';
  vi.stubGlobal('navigation', {
    currentEntry: { index: 4 },
    entries: () => [link.href, link.href, 'add', 'add/site', 'site'].map((url, index) => ({ index, url }))
  });
  const go = vi.spyOn(window.history, 'go').mockImplementation(() => undefined);
  const stop = installAndroidBack();
  expect(back()).toBe(false);
  expect(go).toHaveBeenCalledWith(-3);
  stop();
});

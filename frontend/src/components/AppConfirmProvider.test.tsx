// @vitest-environment happy-dom

import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { useChoose, useConfirm, useDialogOpen } from 'lus-design/components/confirm-dialog';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, expect, it, vi } from 'vitest';

import { AppConfirmProvider } from './AppConfirmProvider';

import { queryKeys } from '@/lib/query-keys';

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
const client = new QueryClient();
let root: ReturnType<typeof createRoot>;

afterEach(async () => {
  await act(async () => root.unmount());
  client.clear();
  document.body.replaceChildren();
});

async function renderDialog() {
  const answer = vi.fn();
  function Probe() {
    const confirm = useConfirm();
    const choose = useChoose();
    const open = useDialogOpen();
    return (
      <>
        <output>{open ? 'open' : 'closed'}</output>
        <button onClick={() => void confirm('Delete this file?', { destructive: true }).then(answer)}>
          Delete
        </button>
        <button onClick={() => void choose('Pick one', { actions: [
          { value: 'keep', label: 'Keep' },
          { value: 'move', label: 'Move' },
          { value: 'remove', label: 'Remove', variant: 'destructive', separated: true }
        ] }).then(answer)}>Menu</button>
      </>
    );
  }
  client.setQueryData(queryKeys.settings.shortcuts(), {
    bindings: { dialogConfirm: 'y', dialogCancel: 'n' }
  });
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root.render(
    <QueryClientProvider client={client}>
      <AppConfirmProvider><Probe /></AppConfirmProvider>
    </QueryClientProvider>
  ));
  return { host, answer };
}

it.each([['y', true], ['n', false]] as const)(
  'honours the configured %s binding even with Cancel focused',
  async (key, confirmed) => {
    const { host, answer } = await renderDialog();
    await act(async () => host.querySelector('button')!.click());
    expect(host.querySelector('output')!.textContent).toBe('open');
    const cancel = document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button')[1]!;
    cancel.focus();
    await act(async () => {
      cancel.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
      cancel.dispatchEvent(new KeyboardEvent('keydown', { key, ctrlKey: true, bubbles: true }));
    });
    expect(answer).not.toHaveBeenCalled();
    await act(async () => {
      cancel.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
    });
    expect(answer).toHaveBeenCalledExactlyOnceWith(confirmed);
    expect(host.querySelector('output')!.textContent).toBe('closed');
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  }
);

it('returns the selected menu action and distinguishes cancellation on reopening', async () => {
  const { host, answer } = await renderDialog();
  const open = host.querySelectorAll('button')[1]!;
  for (const [label, expected] of [['Move', 'move'], ['Remove', 'remove'], ['Cancel', null]]) {
    await act(async () => open.click());
    const buttons = Array.from(document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button'));
    expect(buttons.map(b => b.textContent)).toEqual(['Keep', 'Move', 'Remove', 'Cancel']);
    await act(async () => buttons.find(b => b.textContent === label)!.click());
    expect(answer).toHaveBeenLastCalledWith(expected);
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  }
  expect(answer).toHaveBeenCalledTimes(3);
});

it('keeps shortcuts in the dialog until both overlapping prompts have answers', async () => {
  const { host, answer } = await renderDialog();
  await act(async () => host.querySelectorAll('button').forEach(button => button.click()));
  const press = (key: string) => act(async () => {
    window.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
  });
  await press('n');
  expect(answer.mock.calls).toEqual([[false]]);
  expect(host.querySelector('output')!.textContent).toBe('open');
  await press('y');
  expect(answer.mock.calls).toEqual([[false], ['keep']]);
  expect(host.querySelector('output')!.textContent).toBe('closed');
});

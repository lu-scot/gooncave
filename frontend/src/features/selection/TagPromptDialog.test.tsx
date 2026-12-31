// @vitest-environment happy-dom

import { TagPromptDialog } from 'lus-design/features/selection/TagPromptDialog';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, describe, expect, it, vi } from 'vitest';

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

let root: ReturnType<typeof createRoot> | null = null;

afterEach(async () => {
  await act(async () => root?.unmount());
  root = null;
  document.body.innerHTML = '';
});

describe('TagPromptDialog', () => {
  it('adds the tags under the category chosen in the same select as on the open file', async () => {
    const onSubmit = vi.fn();
    const host = document.createElement('div');
    document.body.append(host);
    root = createRoot(host);
    await act(async () =>
      root?.render(
        <TagPromptDialog
          title="Add tags to 2 files"
          confirmLabel="Add"
          withCategory
          onSubmit={onSubmit}
          onClose={vi.fn()}
        />
      )
    );
    const select = document.querySelector<HTMLSelectElement>('select[aria-label="Tag category"]');
    const input = document.querySelector<HTMLInputElement>('#selection-tag-input');
    expect(select).not.toBeNull();
    await act(async () => {
      select!.value = 'lore';
      select!.dispatchEvent(new Event('change', { bubbles: true }));
      // React tracks a controlled input's value, so it is set through the element's own setter.
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, 'fox');
      input!.dispatchEvent(new Event('input', { bubbles: true }));
    });
    const add = [...document.querySelectorAll('button')].find((button) => button.textContent === 'Add');
    await act(async () => add!.click());
    expect(onSubmit).toHaveBeenCalledWith(['fox'], 'lore');
  });
});

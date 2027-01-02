// @vitest-environment happy-dom

import { useMediaZoom } from 'lus-design/helpers/features/file-detail/useMediaZoom';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';


Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

const decode = vi.fn(() => Promise.resolve());
let root: ReturnType<typeof createRoot>;
let container: HTMLElement;

beforeEach(() => {
  HTMLImageElement.prototype.decode = decode;
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.restoreAllMocks();
  decode.mockClear();
});

function Viewer({ fullscreen }: { fullscreen: boolean }) {
  const zoom = useMediaZoom(fullscreen, 'one');
  return (
    <div ref={zoom.wrapRef} data-transform={zoom.transform} {...zoom.handlers}>
      <img className="file-detail-media" alt="" />
    </div>
  );
}

const show = (fullscreen: boolean) => {
  act(() => root.render(<Viewer fullscreen={fullscreen} />));
  return container.firstElementChild as HTMLElement;
};

const pointer = (fine: boolean) =>
  vi.spyOn(window, 'matchMedia').mockReturnValue({ matches: fine } as MediaQueryList);

const wheel = (wrap: HTMLElement, deltaY: number, ctrlKey = false) =>
  act(() => {
    wrap.dispatchEvent(new WheelEvent('wheel', { deltaY, ctrlKey, cancelable: true }));
  });

it('glides to a mouse notch, and follows a pinch or a press at once', () => {
  pointer(true);
  const wrap = show(true);
  wheel(wrap, -120);
  expect(wrap.dataset.transform).toMatch(/scale\(1\.28/);
  expect(wrap.hasAttribute('data-zoom-notch')).toBe(true);
  wheel(wrap, -6, true);
  expect(wrap.hasAttribute('data-zoom-notch')).toBe(false);
  wheel(wrap, -120);
  act(() => {
    wrap.dispatchEvent(new PointerEvent('pointerdown', { pointerType: 'touch', isPrimary: true, bubbles: true }));
  });
  expect(wrap.hasAttribute('data-zoom-notch')).toBe(false);
});

it('decodes the picture ahead of a zoom once it is fullscreen', () => {
  pointer(true);
  show(false);
  expect(decode).not.toHaveBeenCalled();
  show(true);
  expect(decode).toHaveBeenCalledTimes(1);
});

it('leaves the picture to the browser on a phone', () => {
  pointer(false);
  show(true);
  expect(decode).not.toHaveBeenCalled();
});

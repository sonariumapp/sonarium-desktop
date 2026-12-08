type ResizeObserverLike = new (callback: ResizeObserverCallback) => {
  observe(target: Element, options?: ResizeObserverOptions): void;
  unobserve(target: Element): void;
  disconnect(): void;
};

const parseSize = (value: string | null): number | null => {
  if (value === null) {
    return null;
  }
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : null;
};

const buildEntry = (target: Element, inlineSize: number, blockSize: number) => {
  const size = {
    inlineSize,
    blockSize,
  } as ResizeObserverSize;
  const contentRect = {
    width: inlineSize,
    height: blockSize,
    top: 0,
    left: 0,
    bottom: blockSize,
    right: inlineSize,
    x: 0,
    y: 0,
    toJSON: () => ({}),
  } as DOMRectReadOnly;
  return {
    target,
    borderBoxSize: [size],
    contentBoxSize: [size],
    contentRect,
    devicePixelContentBoxSize: [size],
  } as ResizeObserverEntry;
};

const setupMatchMediaMock = () => {
  window.matchMedia = vi.fn().mockImplementation((query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
    addListener: vi.fn(),
    removeListener: vi.fn(),
    dispatchEvent: vi.fn(),
  }));
};

const setupResizeObserverMock = () => {
  // @tanstack/virtual-core >= 3.19 stopped reading sizes from ResizeObserver
  // entries and re-reads clientWidth/clientHeight directly. jsdom reports 0 for
  // both, so expose the test-declared sizes there too. Elements without test
  // attributes keep jsdom's 0, matching the previous behavior.
  const testSize = (element: Element, axis: 'inline' | 'block'): number => {
    const inline = parseSize(
      element.getAttribute('data-test-resize-observer-inline-size'),
    );
    const block = parseSize(
      element.getAttribute('data-test-resize-observer-block-size'),
    );
    if (axis === 'inline') {
      return inline ?? block ?? 0;
    }
    return block ?? inline ?? 0;
  };
  for (const [property, axis] of [
    ['clientWidth', 'inline'],
    ['clientHeight', 'block'],
  ] as const) {
    Object.defineProperty(Element.prototype, property, {
      configurable: true,
      get(this: Element) {
        return testSize(this, axis);
      },
    });
  }

  class ResizeObserverMock {
    private callback: ResizeObserverCallback;
    constructor(callback: ResizeObserverCallback) {
      this.callback = callback;
    }
    observe(target: Element, options?: ResizeObserverOptions): void {
      void options;
      const inlineAttr = parseSize(
        target.getAttribute('data-test-resize-observer-inline-size'),
      );
      const blockAttr = parseSize(
        target.getAttribute('data-test-resize-observer-block-size'),
      );
      if (inlineAttr === null && blockAttr === null) {
        return;
      }
      const inlineSize = inlineAttr ?? blockAttr ?? 0;
      const blockSize = blockAttr ?? inlineAttr ?? 0;
      const entry = buildEntry(target, inlineSize, blockSize);
      this.callback([entry], this);
    }
    unobserve(target: Element): void {
      void target;
    }
    disconnect(): void {}
  }

  (globalThis as { ResizeObserver?: ResizeObserverLike }).ResizeObserver =
    ResizeObserverMock;
};

export const setupDomMocks = () => {
  setupMatchMediaMock();
  setupResizeObserverMock();

  Element.prototype.hasPointerCapture = vi.fn().mockReturnValue(false);
  Element.prototype.setPointerCapture = vi.fn();
  Element.prototype.releasePointerCapture = vi.fn();
  Element.prototype.scrollIntoView = vi.fn();
  window.scrollTo = vi.fn();
  Element.prototype.getAnimations = () => [];
  globalThis.CSS = { supports: () => true } as unknown as typeof CSS;
  (SVGElement.prototype as SVGGraphicsElement).getBBox = vi
    .fn()
    .mockReturnValue({ x: 0, y: 0, width: 0, height: 0 });
};

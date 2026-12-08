import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { playbackManager } from '../services/playback';
import { useQueueStore } from '../stores/queue/queueStore';
import { useSoundStore } from '../stores/soundStore';
import { findSpatialCandidate, KeypadNavigation } from './KeypadNavigation';

describe('KeypadNavigation & Google TV D-Pad Support', () => {
  const originalUserAgent = navigator.userAgent;

  beforeEach(() => {
    Object.defineProperty(navigator, 'userAgent', {
      value:
        'Mozilla/5.0 (Linux; Android 14; Chromecast Build/UTTC) AppleWebKit/537.36 Chrome/126.0.0.0 Mobile Safari/537.36',
      configurable: true,
    });
    document.documentElement.setAttribute('data-android-tv', 'true');
  });

  afterEach(() => {
    Object.defineProperty(navigator, 'userAgent', {
      value: originalUserAgent,
      configurable: true,
    });
    document.documentElement.removeAttribute('data-android-tv');
    delete (window as unknown as { __NUCLEAR_BACK__?: () => boolean })
      .__NUCLEAR_BACK__;
    vi.restoreAllMocks();
  });

  it('finds the closest neighbor in all four 2D D-pad directions', () => {
    const rects = new Map<string, DOMRect>([
      ['b00', new DOMRect(0, 0, 100, 50)],
      ['b01', new DOMRect(120, 0, 100, 50)],
      ['b10', new DOMRect(0, 80, 100, 50)],
      ['b11', new DOMRect(120, 80, 100, 50)],
    ]);

    const makeEl = (id: string) => {
      const el = document.createElement('button');
      el.textContent = id;
      el.getBoundingClientRect = () => rects.get(id)!;
      return el;
    };

    const b00 = makeEl('b00');
    const b01 = makeEl('b01');
    const b10 = makeEl('b10');
    const b11 = makeEl('b11');

    expect(
      findSpatialCandidate(rects.get('b00')!, [b01, b10, b11], 'right'),
    ).toBe(b01);
    expect(
      findSpatialCandidate(rects.get('b00')!, [b01, b10, b11], 'down'),
    ).toBe(b10);
    expect(
      findSpatialCandidate(rects.get('b11')!, [b00, b01, b10], 'left'),
    ).toBe(b10);
    expect(findSpatialCandidate(rects.get('b11')!, [b00, b01, b10], 'up')).toBe(
      b01,
    );
  });

  it('navigates 2D DOM elements using ArrowRight/ArrowDown/ArrowLeft/ArrowUp and scrolls into view', () => {
    render(
      <div>
        <KeypadNavigation />
        <button type="button">TopLeft</button>
        <button type="button">TopRight</button>
        <button type="button">BottomLeft</button>
        <button type="button">BottomRight</button>
      </div>,
    );

    const tl = screen.getByText('TopLeft');
    const tr = screen.getByText('TopRight');
    const bl = screen.getByText('BottomLeft');
    const br = screen.getByText('BottomRight');

    tl.getBoundingClientRect = () => new DOMRect(0, 0, 100, 40);
    tr.getBoundingClientRect = () => new DOMRect(120, 0, 100, 40);
    bl.getBoundingClientRect = () => new DOMRect(0, 70, 100, 40);
    br.getBoundingClientRect = () => new DOMRect(120, 70, 100, 40);

    const scrollSpy = vi.fn();
    tr.scrollIntoView = scrollSpy;
    bl.scrollIntoView = scrollSpy;
    br.scrollIntoView = scrollSpy;
    tl.scrollIntoView = scrollSpy;

    tl.focus();
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    expect(document.activeElement).toBe(tr);

    fireEvent.keyDown(window, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(br);

    fireEvent.keyDown(window, { key: 'ArrowLeft' });
    expect(document.activeElement).toBe(bl);

    fireEvent.keyDown(window, { key: 'ArrowUp' });
    expect(document.activeElement).toBe(tl);
    expect(scrollSpy).toHaveBeenCalled();
  });

  it('preserves ArrowLeft/ArrowRight on range sliders while moving focus out with ArrowDown', () => {
    render(
      <div>
        <KeypadNavigation />
        <input aria-label="Volume" type="range" min={0} max={100} defaultValue={50} />
        <button type="button">NextControl</button>
      </div>,
    );

    const slider = screen.getByLabelText('Volume');
    const btn = screen.getByText('NextControl');
    slider.getBoundingClientRect = () => new DOMRect(0, 0, 200, 30);
    btn.getBoundingClientRect = () => new DOMRect(0, 60, 120, 40);

    slider.focus();
    fireEvent.keyDown(slider, { key: 'ArrowRight' });
    expect(document.activeElement).toBe(slider);

    fireEvent.keyDown(slider, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(btn);
  });

  it('handles TV remote media transport keys and Escape back navigation', () => {
    const toggleSpy = vi
      .spyOn(playbackManager, 'toggle')
      .mockImplementation(() => {});
    const nextSpy = vi.fn();
    const prevSpy = vi.fn();
    const seekSpy = vi.fn();
    useQueueStore.setState({ goToNext: nextSpy, goToPrevious: prevSpy });
    useSoundStore.setState({ duration: 200, seek: 50, seekTo: seekSpy });

    const backMock = vi.fn(() => true);
    (window as unknown as { __NUCLEAR_BACK__?: () => boolean }).__NUCLEAR_BACK__ =
      backMock;

    render(<KeypadNavigation />);

    fireEvent.keyDown(window, { key: 'MediaPlayPause' });
    expect(toggleSpy).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(window, { key: 'MediaTrackNext' });
    expect(nextSpy).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(window, { key: 'MediaTrackPrevious' });
    expect(prevSpy).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(window, { key: 'MediaFastForward' });
    expect(seekSpy).toHaveBeenCalledWith(60);

    fireEvent.keyDown(window, { key: 'MediaRewind' });
    expect(seekSpy).toHaveBeenCalledWith(40);

    fireEvent.keyDown(window, { key: 'Escape' });
    expect(backMock).toHaveBeenCalledTimes(1);
  });
});

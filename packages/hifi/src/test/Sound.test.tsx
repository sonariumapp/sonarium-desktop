import { act, render } from '@testing-library/react';

import { Sound } from '../Sound';
import { AudioSource } from '../types';
import {
  FLAC_SOURCE_A,
  FLAC_SOURCE_B,
  MP3_SOURCE,
} from './fixtures/audioSources';
import {
  fireMediaCanPlay,
  fireMediaLoadStart,
  loadedAudio,
  resetMediaSpies,
  setupAudioContextMock,
} from './test-utils';

const httpSource: AudioSource = { url: '/a.mp3', protocol: 'http' };

describe('Sound', () => {
  it('sets currentTime on the active audio element when seek changes', () => {
    const { restore } = setupAudioContextMock();

    const { rerender } = render(<Sound src={httpSource} status="paused" />);

    rerender(<Sound src={httpSource} status="paused" seek={42} />);

    const audios = document.querySelectorAll('audio');
    const active = audios[0] as HTMLAudioElement;
    expect(active.currentTime).toBe(42);

    restore();
  });

  it('calls play after loading a new source while status is playing', () => {
    const { restore } = setupAudioContextMock();
    const sourceA: AudioSource = { url: '/a.mp3', protocol: 'http' };
    const sourceB: AudioSource = { url: '/b.mp3', protocol: 'http' };

    const { rerender } = render(<Sound src={sourceA} status="playing" />);

    const { playMock } = resetMediaSpies();

    rerender(<Sound src={sourceB} status="playing" />);

    const audio = document.querySelector('audio')!;
    act(() => {
      fireMediaCanPlay(audio);
    });

    expect(playMock).toHaveBeenCalled();
    restore();
  });

  it('does not call play after loading a new source while status is paused', () => {
    const { restore } = setupAudioContextMock();
    const sourceA: AudioSource = { url: '/a.mp3', protocol: 'http' };
    const sourceB: AudioSource = { url: '/b.mp3', protocol: 'http' };

    const { rerender } = render(<Sound src={sourceA} status="paused" />);

    const { playMock } = resetMediaSpies();

    rerender(<Sound src={sourceB} status="paused" />);

    expect(playMock).not.toHaveBeenCalled();
    restore();
  });

  it('requests play immediately when a playing source switch starts', () => {
    const { restore } = setupAudioContextMock();
    const sourceA: AudioSource = { url: '/a.mp3', protocol: 'http' };
    const sourceB: AudioSource = { url: '/b.mp3', protocol: 'http' };

    const { rerender } = render(<Sound src={sourceA} status="playing" />);

    const audio = document.querySelector('audio')!;
    act(() => {
      fireMediaLoadStart(audio);
      fireMediaCanPlay(audio);
    });

    rerender(<Sound src={sourceA} status="stopped" />);
    act(() => {
      fireMediaLoadStart(audio);
    });

    const { playMock } = resetMediaSpies();

    rerender(<Sound src={sourceB} status="playing" />);

    // Do not wait for canplay: a source swap can arrive after canplay has
    // already fired, which used to leave the queue stuck on a silent track.
    expect(playMock).toHaveBeenCalled();

    act(() => {
      fireMediaCanPlay(audio);
    });

    expect(playMock).toHaveBeenCalled();
    restore();
  });

  it('plays when status changes from stopped to playing and audio is already buffered', () => {
    const { restore } = setupAudioContextMock();
    const source: AudioSource = { url: '/a.mp3', protocol: 'http' };

    const { rerender } = render(<Sound src={source} status="stopped" />);

    const audio = document.querySelector('audio')!;
    act(() => {
      fireMediaCanPlay(audio);
    });

    const { playMock } = resetMediaSpies();

    rerender(<Sound src={source} status="playing" />);

    expect(playMock).toHaveBeenCalled();
    restore();
  });

  it('plays the new source when the queue auto-advances without an intermediate render', () => {
    const { restore } = setupAudioContextMock();
    const sourceA: AudioSource = { url: '/a.mp3', protocol: 'http' };
    const sourceB: AudioSource = { url: '/b.mp3', protocol: 'http' };

    const { rerender } = render(<Sound src={sourceA} status="playing" />);
    const audio = document.querySelector('audio')!;

    act(() => {
      fireMediaCanPlay(audio);
    });

    const { playMock } = resetMediaSpies();

    rerender(<Sound src={sourceB} status="playing" />);

    act(() => {
      fireMediaLoadStart(audio);
      fireMediaCanPlay(audio);
    });

    expect(playMock).toHaveBeenCalled();
    restore();
  });

  it.each([
    {
      name: 'first load of a typed source',
      sources: [FLAC_SOURCE_A],
      expected: {
        src: null,
        children: '<source src="/a.flac" type="audio/flac">',
      },
    },
    {
      name: 'typed source followed by an untyped one',
      sources: [FLAC_SOURCE_A, MP3_SOURCE],
      expected: { src: '/a.mp3', children: '' },
    },
    {
      name: 'untyped source followed by a typed one',
      sources: [MP3_SOURCE, FLAC_SOURCE_A],
      expected: {
        src: null,
        children: '<source src="/a.flac" type="audio/flac">',
      },
    },
    {
      name: 'typed source followed by another typed one',
      sources: [FLAC_SOURCE_A, FLAC_SOURCE_B],
      expected: {
        src: null,
        children: '<source src="/b.flac" type="audio/flac">',
      },
    },
  ])('loads the audio element correctly: $name', ({ sources, expected }) => {
    const { restore } = setupAudioContextMock();
    const { rerender } = render(<Sound src={sources[0]} status="paused" />);
    sources
      .slice(1)
      .forEach((source) => rerender(<Sound src={source} status="paused" />));

    expect(loadedAudio()).toEqual(expected);
    restore();
  });

  it('applies the volume prop to the audio element', () => {
    const { restore } = setupAudioContextMock();

    render(<Sound src={httpSource} status="paused" volume={50} />);

    const audio = document.querySelector('audio') as HTMLAudioElement;
    expect(audio.volume).toBe(0.5);

    restore();
  });

  it('pauses, tears down media source, and ignores late ended events when unmounted', () => {
    const { restore } = setupAudioContextMock();
    const onEnd = vi.fn();
    const { unmount } = render(
      <Sound src={httpSource} status="playing" onEnd={onEnd} />,
    );

    const audio = document.querySelector('audio') as HTMLAudioElement;
    const loadSpy = vi.spyOn(audio, 'load');
    const { pauseMock } = resetMediaSpies();

    unmount();

    expect(pauseMock).toHaveBeenCalled();
    // Teardown must leave `audio.muted === false` so Linux WirePlumber does not
    // persist `mute: true` across track switches and silence `webaudio` sinks.
    expect(audio.muted).toBe(false);
    expect(audio.getAttribute('src')).toBeNull();
    expect(audio.innerHTML).toBe('');
    expect(loadSpy).toHaveBeenCalled();

    act(() => {
      audio.dispatchEvent(new Event('ended'));
    });
    expect(onEnd).not.toHaveBeenCalled();

    restore();
  });

  it('immediately pauses if pending audio.play() resolves after status becomes paused', async () => {
    const { restore } = setupAudioContextMock();
    let resolvePlay!: () => void;
    const playSpy = vi
      .spyOn(window.HTMLMediaElement.prototype, 'play')
      .mockImplementation(
        () =>
          new Promise<void>((resolve) => {
            resolvePlay = resolve;
          }),
      );

    const { rerender } = render(<Sound src={httpSource} status="playing" />);
    const audio = document.querySelector('audio') as HTMLAudioElement;
    act(() => {
      fireMediaCanPlay(audio);
    });
    expect(playSpy).toHaveBeenCalledTimes(1);

    const { pauseMock } = resetMediaSpies();
    rerender(<Sound src={httpSource} status="paused" />);
    pauseMock.mockClear();

    await act(async () => {
      resolvePlay();
      await Promise.resolve();
    });

    expect(pauseMock).toHaveBeenCalledTimes(1);
    playSpy.mockRestore();
    restore();
  });

  it('does not rewrite audio.currentTime on passive position updates when seekVersion is unchanged', () => {
    const { restore } = setupAudioContextMock();
    const { rerender } = render(
      <Sound src={httpSource} status="playing" seek={0} seekVersion={0} />,
    );
    const audio = document.querySelector('audio') as HTMLAudioElement;
    let timeValue = 25;
    const setTimeSpy = vi.fn((next: number) => {
      timeValue = next;
    });
    Object.defineProperty(audio, 'currentTime', {
      get: () => timeValue,
      set: setTimeSpy,
      configurable: true,
    });

    // Simulate MSE/playback lagging 2 seconds behind reported seek prop without seekVersion bump
    rerender(
      <Sound src={httpSource} status="playing" seek={20} seekVersion={0} />,
    );
    expect(setTimeSpy).not.toHaveBeenCalled();

    // Explicit seek bumps seekVersion and writes audio.currentTime once
    rerender(
      <Sound src={httpSource} status="playing" seek={60} seekVersion={1} />,
    );
    expect(setTimeSpy).toHaveBeenCalledTimes(1);
    expect(setTimeSpy).toHaveBeenCalledWith(60);

    // Seeking twice to the same timestamp still works when seekVersion increments again
    timeValue = 75;
    rerender(
      <Sound src={httpSource} status="playing" seek={60} seekVersion={2} />,
    );
    expect(setTimeSpy).toHaveBeenCalledTimes(2);
    expect(setTimeSpy).toHaveBeenLastCalledWith(60);

    restore();
  });

  it('ignores timeupdate events while the audio element is actively seeking', () => {
    const { restore } = setupAudioContextMock();
    const onTimeUpdate = vi.fn();
    render(
      <Sound
        src={httpSource}
        status="playing"
        seek={0}
        seekVersion={0}
        onTimeUpdate={onTimeUpdate}
      />,
    );
    const audio = document.querySelector('audio') as HTMLAudioElement;
    Object.defineProperty(audio, 'seeking', {
      value: true,
      configurable: true,
    });
    Object.defineProperty(audio, 'currentTime', {
      value: 12,
      configurable: true,
    });

    act(() => {
      audio.dispatchEvent(new Event('timeupdate'));
    });
    expect(onTimeUpdate).not.toHaveBeenCalled();

    Object.defineProperty(audio, 'seeking', {
      value: false,
      configurable: true,
    });
    act(() => {
      audio.dispatchEvent(new Event('timeupdate'));
    });
    expect(onTimeUpdate).toHaveBeenCalledTimes(1);
    expect(onTimeUpdate).toHaveBeenCalledWith(
      expect.objectContaining({ position: 12 }),
    );

    restore();
  });

  it('ignores initial timeupdate at 0 until startPositionSeconds is applied on loadedmetadata', () => {
    const { restore } = setupAudioContextMock();
    const onTimeUpdate = vi.fn();
    render(
      <Sound
        src={{ url: '/a.mp3', protocol: 'http', startPositionSeconds: 45 }}
        status="playing"
        onTimeUpdate={onTimeUpdate}
      />,
    );
    const audio = document.querySelector('audio') as HTMLAudioElement;

    act(() => {
      audio.dispatchEvent(new Event('timeupdate'));
    });
    expect(onTimeUpdate).not.toHaveBeenCalled();

    act(() => {
      audio.dispatchEvent(new Event('loadedmetadata'));
    });
    expect(audio.currentTime).toBe(45);

    act(() => {
      audio.dispatchEvent(new Event('timeupdate'));
    });
    expect(onTimeUpdate).toHaveBeenCalledTimes(1);
    expect(onTimeUpdate).toHaveBeenCalledWith(
      expect.objectContaining({ position: 45 }),
    );

    restore();
  });
});

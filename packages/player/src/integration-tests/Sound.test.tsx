import { act, waitFor } from '@testing-library/react';

import { AudioSource } from '@nuclearplayer/hifi';

import { useSettingsStore } from '../stores/settingsStore';
import { useSoundStore } from '../stores/soundStore';
import { SoundWrapper } from './Sound.test-wrapper';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn().mockResolvedValue(9100),
}));

const srcA: AudioSource = { url: '/a.mp3', protocol: 'http' };
const srcB: AudioSource = { url: '/b.mp3', protocol: 'http' };

describe('Sound component', () => {
  it('mounts app and renders Sound only after src is set', async () => {
    await SoundWrapper.mount();
    expect(document.querySelectorAll('audio').length).toBe(0);

    SoundWrapper.setSrc(srcA);
    await waitFor(() =>
      expect(document.querySelectorAll('audio').length).toBe(1),
    );
  });

  it('plays, seeks, and pauses via store actions', async () => {
    await SoundWrapper.mount();
    SoundWrapper.setSrc(srcA);
    SoundWrapper.play();

    const playMock = window.HTMLMediaElement.prototype
      .play as unknown as ReturnType<typeof vi.fn>;
    const pauseMock = window.HTMLMediaElement.prototype
      .pause as unknown as ReturnType<typeof vi.fn>;

    await waitFor(() => {
      expect(SoundWrapper.getAudios().length).toBeGreaterThan(0);
    });
    SoundWrapper.fireCanPlay();

    await waitFor(() => expect(playMock).toHaveBeenCalled());
    playMock.mockClear();
    pauseMock.mockClear();

    SoundWrapper.pause();
    await waitFor(() => expect(pauseMock).toHaveBeenCalled());

    SoundWrapper.play();
    await waitFor(() => expect(playMock).toHaveBeenCalled());

    SoundWrapper.seekTo(37);
    await waitFor(() => {
      const audio = SoundWrapper.getAudios()[0];
      expect(audio).toBeDefined();
      expect(audio?.currentTime).toBe(37);
    });
  });

  it('does not rewrite audio.currentTime or remount audio during playback updates', async () => {
    await SoundWrapper.mount();
    SoundWrapper.setSrc(srcA);
    SoundWrapper.play();

    await waitFor(() => {
      expect(SoundWrapper.getAudios().length).toBe(1);
    });
    const audio = SoundWrapper.getAudios()[0];
    let currentTimeVal = 15;
    const setTimeSpy = vi.fn((next: number) => {
      currentTimeVal = next;
    });
    Object.defineProperty(audio, 'currentTime', {
      get: () => currentTimeVal,
      set: setTimeSpy,
      configurable: true,
    });

    const initialSeekVersion = useSoundStore.getState().seekVersion;
    act(() => {
      useSoundStore.getState().updatePlayback(10, 120);
    });

    expect(useSoundStore.getState().seekVersion).toBe(initialSeekVersion);
    expect(setTimeSpy).not.toHaveBeenCalled();
    expect(SoundWrapper.getAudios()[0]).toBe(audio);

    act(() => {
      useSoundStore.getState().seekTo(500);
    });
    expect(useSoundStore.getState().seek).toBe(120);
    expect(useSoundStore.getState().seekVersion).toBe(initialSeekVersion + 1);
    await waitFor(() => {
      expect(setTimeSpy).toHaveBeenCalledTimes(1);
      expect(setTimeSpy).toHaveBeenCalledWith(120);
    });
  });

  it('crossfades on src change when crossfadeMs > 0', async () => {
    await SoundWrapper.mount();
    SoundWrapper.setCrossfadeMs(40);
    SoundWrapper.setSrc(srcA);
    SoundWrapper.play();

    vi.useFakeTimers();
    SoundWrapper.setSrc(srcB);
    await act(async () => {
      await vi.runOnlyPendingTimersAsync();
    });
    vi.useRealTimers();

    const audios = SoundWrapper.getAudios();
    const sources = [...audios].flatMap((a) =>
      [...a.querySelectorAll('source')].map((s) => s.getAttribute('src')),
    );
    expect(sources.every((s) => s === '/b.mp3')).toBe(true);
  });

  it('mounts a fresh audio element when src.url changes directly so Web Audio graphs never stay bound to a reloaded element', async () => {
    await SoundWrapper.mount();
    SoundWrapper.setSrc(srcA);
    await waitFor(() => {
      expect(SoundWrapper.getAudios()).toHaveLength(1);
    });
    const audioBefore = SoundWrapper.getAudios()[0];

    SoundWrapper.setSrc(srcB);
    await waitFor(() => {
      const audios = SoundWrapper.getAudios();
      expect(audios).toHaveLength(1);
      expect(audios[0]).not.toBe(audioBefore);
    });
  });

  it('remounts a fresh audio element at seek target and on repeat-one loop on Linux WebKitGTK while preserving duration', async () => {
    const originalUserAgentDescriptor = Object.getOwnPropertyDescriptor(
      window.navigator,
      'userAgent',
    );
    Object.defineProperty(window.navigator, 'userAgent', {
      value:
        'Mozilla/5.0 (X11; Ubuntu; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/60.5 Safari/605.1.15',
      configurable: true,
    });

    try {
      await SoundWrapper.mount();
      await SoundWrapper.initAndPlay();

      const audioInitial = SoundWrapper.getAudios()[0];
      expect(audioInitial).toBeDefined();

      // Passive playback updates keep the same <audio> element and preserve duration against NaN
      act(() => {
        useSoundStore.getState().updatePlayback(10, 120);
      });
      expect(SoundWrapper.getAudios()[0]).toBe(audioInitial);
      expect(useSoundStore.getState().duration).toBe(120);

      act(() => {
        useSoundStore.getState().updatePlayback(12, Number.NaN);
      });
      expect(useSoundStore.getState().duration).toBe(120);

      // Seeking remounts a fresh <audio> element at 45s without clearing duration
      act(() => {
        SoundWrapper.seekTo(45);
      });

      let audioAfterSeek!: HTMLAudioElement;
      await waitFor(() => {
        const audios = SoundWrapper.getAudios();
        expect(audios).toHaveLength(1);
        expect(audios[0]).not.toBe(audioInitial);
        audioAfterSeek = audios[0];
      });
      expect(useSoundStore.getState().duration).toBe(120);

      act(() => {
        audioAfterSeek.dispatchEvent(new Event('loadedmetadata'));
      });
      expect(audioAfterSeek.currentTime).toBe(45);

      // Reach natural end of track, then repeat-one remounts a fresh <audio> element at 0s
      act(() => {
        useSoundStore.getState().updatePlayback(120, 120);
      });
      useSettingsStore.setState({
        values: { 'core.playback.repeat': 'one' },
      });
      SoundWrapper.fireEnded();

      await waitFor(() => {
        const audios = SoundWrapper.getAudios();
        expect(audios).toHaveLength(1);
        expect(audios[0]).not.toBe(audioAfterSeek);
      });
      expect(useSoundStore.getState().seek).toBe(0);
    } finally {
      useSettingsStore.setState({ values: {} });
      if (originalUserAgentDescriptor) {
        Object.defineProperty(
          window.navigator,
          'userAgent',
          originalUserAgentDescriptor,
        );
      }
    }
  });
});

describe('Repeat mode behavior when a track ends', () => {
  beforeEach(() => {
    useSoundStore.setState({
      src: null,
      status: 'stopped',
      seek: 0,
      duration: 0,
      crossfadeMs: 0,
      preload: 'auto',
      crossOrigin: '',
    });
    useSettingsStore.setState({ values: {} });
  });

  it('advances to next track when repeat is off', async () => {
    await SoundWrapper.mount();
    await SoundWrapper.initAndPlay();
    expect(SoundWrapper.nowPlayingTitle).toBe('Track 1');

    SoundWrapper.fireEnded();

    await waitFor(() => {
      expect(SoundWrapper.nowPlayingTitle).toBe('Track 2');
      expect(SoundWrapper.currentQueueItemTitle).toBe('Track 2');
    });
  });

  it('replays the same track when repeat is one', async () => {
    await SoundWrapper.mount();
    useSettingsStore.setState({
      values: { 'core.playback.repeat': 'one' },
    });
    await SoundWrapper.initAndPlay();

    SoundWrapper.fireEnded();

    await waitFor(() => {
      expect(SoundWrapper.nowPlayingTitle).toBe('Track 1');
      expect(SoundWrapper.currentQueueItemTitle).toBe('Track 1');
    });
  });

  it('wraps to first track when repeat is all and last track ends', async () => {
    await SoundWrapper.mount();
    useSettingsStore.setState({
      values: { 'core.playback.repeat': 'all' },
    });
    await SoundWrapper.initAndPlay(2);
    expect(SoundWrapper.nowPlayingTitle).toBe('Track 3');

    SoundWrapper.fireEnded();

    await waitFor(() => {
      expect(SoundWrapper.nowPlayingTitle).toBe('Track 1');
      expect(SoundWrapper.currentQueueItemTitle).toBe('Track 1');
    });
  });

  it('stays on last track when repeat is off and last track ends', async () => {
    await SoundWrapper.mount();
    await SoundWrapper.initAndPlay(2);
    expect(SoundWrapper.nowPlayingTitle).toBe('Track 3');

    SoundWrapper.fireEnded();

    await waitFor(() => {
      expect(SoundWrapper.nowPlayingTitle).toBe('Track 3');
      expect(SoundWrapper.currentQueueItemTitle).toBe('Track 3');
    });
  });
});

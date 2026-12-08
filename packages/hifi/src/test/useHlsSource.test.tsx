import { render } from '@testing-library/react';
import Hls from 'hls.js';

import { Sound } from '../Sound';
import { SoundError } from '../SoundError';
import { AudioSource } from '../types';
import { initMockLogger } from './mocks/mockLogger';
import { setupAudioContextMock } from './test-utils';

const hlsSource: AudioSource = {
  url: 'https://example.com/stream.m3u8',
  protocol: 'hls',
};

const httpSource: AudioSource = { url: '/a.mp3', protocol: 'http' };

describe('useHlsSource', () => {
  it('uses hls.js when Hls.isSupported() is true, even when native HLS is also available', () => {
    const { restore } = setupAudioContextMock();
    vi.spyOn(Hls, 'isSupported').mockReturnValue(true);
    vi.spyOn(HTMLAudioElement.prototype, 'canPlayType').mockImplementation(
      (type: string) =>
        type === 'application/vnd.apple.mpegurl' ? 'probably' : '',
    );

    render(<Sound src={hlsSource} status="playing" />);

    const audio = document.querySelector('audio') as HTMLAudioElement;
    expect(audio.src).not.toContain('stream.m3u8');

    vi.restoreAllMocks();
    restore();
  });

  it('falls back to native HLS when Hls.isSupported() is false', () => {
    const { restore } = setupAudioContextMock();
    vi.spyOn(Hls, 'isSupported').mockReturnValue(false);
    vi.spyOn(HTMLAudioElement.prototype, 'canPlayType').mockImplementation(
      (type: string) =>
        type === 'application/vnd.apple.mpegurl' ? 'probably' : '',
    );

    render(<Sound src={hlsSource} status="playing" />);

    const audio = document.querySelector('audio') as HTMLAudioElement;
    expect(audio.src).toContain('stream.m3u8');

    vi.restoreAllMocks();
    restore();
  });

  it('does not interfere with non-HLS sources', () => {
    const { restore } = setupAudioContextMock();

    render(<Sound src={httpSource} status="playing" />);

    const audio = document.querySelector('audio') as HTMLAudioElement;
    expect(audio.src).not.toContain('m3u8');

    restore();
  });
});

describe('useHlsSource error handling', () => {
  const setupHlsErrorListener = () => {
    initMockLogger();
    const { restore } = setupAudioContextMock();
    vi.spyOn(Hls, 'isSupported').mockReturnValue(true);
    // Spy before render: the hook registers its error listener and calls
    // loadSource while the initial effect runs. hls.js internals register
    // their own listeners first, so the last ERROR registration is the
    // hook's.
    const onSpy = vi.spyOn(Hls.prototype, 'on');
    const loadSourceSpy = vi.spyOn(Hls.prototype, 'loadSource');

    const onError = vi.fn();
    const onSourceInvalid = vi.fn();
    const { rerender } = render(
      <Sound
        src={hlsSource}
        status="playing"
        onError={onError}
        onSourceInvalid={onSourceInvalid}
      />,
    );

    const errorCall = onSpy.mock.calls
      .filter(([event]) => event === Hls.Events.ERROR)
      .pop();
    if (!errorCall) {
      throw new Error('hls.js error listener was not registered');
    }
    const fireHlsError = (
      data: Partial<{ fatal: boolean; type: string; details: string }>,
    ) => {
      const listener = errorCall[1] as unknown as (
        event: string,
        data: unknown,
      ) => void;
      listener('hlsError', data);
    };
    return {
      onError,
      onSourceInvalid,
      fireHlsError,
      loadSourceSpy,
      rerender,
      restore,
    };
  };

  it('routes fatal network errors to onSourceInvalid', () => {
    const { onError, onSourceInvalid, fireHlsError, restore } =
      setupHlsErrorListener();

    fireHlsError({
      fatal: true,
      type: Hls.ErrorTypes.NETWORK_ERROR,
      details: 'manifestLoadError',
    });

    expect(onSourceInvalid).toHaveBeenCalledTimes(1);
    expect(onError).not.toHaveBeenCalled();

    fireHlsError({
      fatal: true,
      type: Hls.ErrorTypes.NETWORK_ERROR,
      details: 'manifestLoadError',
    });
    expect(onSourceInvalid).toHaveBeenCalledTimes(1);

    vi.restoreAllMocks();
    restore();
  });

  it('rebuilds the instance when the same url is re-set after a fatal network error', () => {
    const {
      onError,
      onSourceInvalid,
      fireHlsError,
      loadSourceSpy,
      rerender,
      restore,
    } = setupHlsErrorListener();

    rerender(
      <Sound
        src={{ ...hlsSource }}
        status="playing"
        onError={onError}
        onSourceInvalid={onSourceInvalid}
      />,
    );
    expect(loadSourceSpy).toHaveBeenCalledTimes(1);

    fireHlsError({
      fatal: true,
      type: Hls.ErrorTypes.NETWORK_ERROR,
      details: 'manifestLoadError',
    });
    expect(onSourceInvalid).toHaveBeenCalledTimes(1);
    expect(onError).not.toHaveBeenCalled();

    rerender(
      <Sound
        src={{ ...hlsSource }}
        status="playing"
        onError={onError}
        onSourceInvalid={onSourceInvalid}
      />,
    );
    expect(loadSourceSpy).toHaveBeenCalledTimes(2);

    vi.restoreAllMocks();
    restore();
  });

  it('attempts media recovery once before reporting a media error', () => {
    const { onError, onSourceInvalid, fireHlsError, restore } =
      setupHlsErrorListener();
    const recoverSpy = vi.spyOn(Hls.prototype, 'recoverMediaError');

    fireHlsError({
      fatal: true,
      type: Hls.ErrorTypes.MEDIA_ERROR,
      details: 'bufferAppendError',
    });

    expect(recoverSpy).toHaveBeenCalledTimes(1);
    expect(onError).not.toHaveBeenCalled();
    expect(onSourceInvalid).not.toHaveBeenCalled();

    fireHlsError({
      fatal: true,
      type: Hls.ErrorTypes.MEDIA_ERROR,
      details: 'bufferAppendError',
    });

    expect(recoverSpy).toHaveBeenCalledTimes(1);
    expect(onError).toHaveBeenCalledTimes(1);
    expect(onError.mock.calls[0][0]).toBeInstanceOf(SoundError);
    expect((onError.mock.calls[0][0] as SoundError).code).toBe(
      'unsupportedFormat',
    );
    expect(onSourceInvalid).not.toHaveBeenCalled();

    vi.restoreAllMocks();
    restore();
  });

  it('reports other fatal errors as loadFailed', () => {
    const { onError, onSourceInvalid, fireHlsError, restore } =
      setupHlsErrorListener();

    fireHlsError({
      fatal: true,
      type: Hls.ErrorTypes.OTHER_ERROR,
      details: 'internalException',
    });

    expect(onError).toHaveBeenCalledTimes(1);
    expect((onError.mock.calls[0][0] as SoundError).code).toBe('loadFailed');
    expect(onSourceInvalid).not.toHaveBeenCalled();

    vi.restoreAllMocks();
    restore();
  });

  it('ignores non-fatal errors', () => {
    const { onError, onSourceInvalid, fireHlsError, restore } =
      setupHlsErrorListener();

    fireHlsError({
      fatal: false,
      type: Hls.ErrorTypes.MEDIA_ERROR,
      details: 'bufferStalledError',
    });

    expect(onError).not.toHaveBeenCalled();
    expect(onSourceInvalid).not.toHaveBeenCalled();

    vi.restoreAllMocks();
    restore();
  });
});

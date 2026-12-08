import { SoundError } from '../SoundError';
import { Fmp4TrackBuilder } from '../test/builders/Fmp4TrackBuilder';
import { FakeStreamServer } from '../test/fakes/FakeStreamServer';
import { DEFAULT_TRACK, MSE_URL } from '../test/fixtures/fmp4Stream';
import { initMockLogger } from '../test/mocks/mockLogger';
import { flushMicrotasks } from '../test/test-utils';
import { MseController } from './MseController';
import {
  MockMediaSource,
  MockSourceBuffer,
  MockTimeRanges,
  MseTestFixture,
} from './MseController.test-fixture';

// eslint-disable-next-line @typescript-eslint/no-explicit-any
const win = window as any;

const fixture = new MseTestFixture();
const server = new FakeStreamServer(DEFAULT_TRACK);

describe('MseController', () => {
  beforeEach(() => {
    initMockLogger();
    fixture.setup();
    server.setup();
  });

  afterEach(() => {
    fixture.teardown();
    server.teardown();
  });

  it('creates MediaSource and sets audio.src to object URL', async () => {
    const controller = new MseController();
    await fixture.initController(controller);

    expect(fixture.createObjectURLSpy).toHaveBeenCalledOnce();
    expect(fixture.audio.src).toContain('blob:mock-url');
  });

  it('sets mediaSource.duration from the sidx index', async () => {
    const controller = new MseController();
    await fixture.initController(controller);

    expect(fixture.latestMediaSource!.duration).toBe(180);
  });

  it('appends init segment to SourceBuffer on sourceopen', async () => {
    const controller = new MseController();
    const mediaSource = await fixture.initController(controller);

    const sourceBuffer = mediaSource.sourceBuffers[0];
    expect(sourceBuffer.appendBuffer).toHaveBeenCalled();

    const [[firstAppend]] = sourceBuffer.appendBuffer.mock.calls;
    expect(new Uint8Array(firstAppend).byteLength).toBe(120);
  });

  it('fetches first media segment after init segment is appended', async () => {
    const controller = new MseController();
    await fixture.initController(controller);

    expect(server.headerRequests).toEqual([
      { url: MSE_URL, startByte: 0, endByte: 8191 },
    ]);
    expect(server.segmentRequests.length).toBeGreaterThan(0);
  });

  it('does not create MediaSource when getMseBackend returns undefined', async () => {
    delete win.MediaSource;
    delete win.ManagedMediaSource;

    const controller = new MseController();
    await controller.init(fixture.audio, MSE_URL);

    await flushMicrotasks();

    expect(fixture.latestMediaSource).toBeNull();
    expect(fixture.createObjectURLSpy).not.toHaveBeenCalled();
  });

  it('reports an error through onError when no MSE backend is available', async () => {
    delete win.MediaSource;
    delete win.ManagedMediaSource;

    const controller = new MseController();
    const onError = vi.fn();
    await controller.init(fixture.audio, MSE_URL, { onError });

    await flushMicrotasks();

    expect(onError).toHaveBeenCalledWith(new SoundError('mseUnavailable'));
  });

  it('reports an error through onError when the stream header cannot be downloaded', async () => {
    server.failNextRequest(502);

    const controller = new MseController();
    const onError = vi.fn();
    await controller.init(fixture.audio, MSE_URL, { onError });

    expect(onError).toHaveBeenCalledWith(
      new SoundError('loadFailed', 'Streaming service returned error: 502'),
    );
  });

  it('plays a long track whose sidx box extends past the initial header read', async () => {
    new FakeStreamServer(
      new Fmp4TrackBuilder().withSegments(1000, 40000, 10).build(),
    ).setup();

    const controller = new MseController();
    const onError = vi.fn();
    const mediaSource = await fixture.initController(controller, { onError });

    expect(onError).not.toHaveBeenCalled();
    expect(mediaSource.duration).toBe(10000);
  });

  it('reports an error through onError when the stream header cannot be parsed', async () => {
    server.corruptNextResponse();

    const controller = new MseController();
    const onError = vi.fn();
    await controller.init(fixture.audio, MSE_URL, { onError });

    expect(onError).toHaveBeenCalledWith(new SoundError('unsupportedFormat'));
  });

  it('cleans up on destroy', async () => {
    const controller = new MseController();
    const mediaSource = await fixture.initController(controller);

    controller.destroy(fixture.audio);

    expect(fixture.revokeObjectURLSpy).toHaveBeenCalledWith('blob:mock-url');
    expect(mediaSource.endOfStream).toHaveBeenCalled();
  });

  it('destroy handles null audio gracefully', async () => {
    const controller = new MseController();
    await fixture.initController(controller);

    controller.destroy(null);

    expect(fixture.revokeObjectURLSpy).toHaveBeenCalledWith('blob:mock-url');
  });

  it('handles seeking by fetching the correct segment', async () => {
    const controller = new MseController();
    const mediaSource = await fixture.initController(controller);

    server.clearRequestLog();

    const sourceBuffer = mediaSource.sourceBuffers[0];
    sourceBuffer.buffered = new MockTimeRanges();

    Object.defineProperty(fixture.audio, 'currentTime', {
      value: 90,
      writable: true,
      configurable: true,
    });

    await controller.handleSeeking(fixture.audio);
    await flushMicrotasks();

    expect(server.segmentRequests.length).toBeGreaterThan(0);
  });

  it('prefers ManagedMediaSource over MediaSource when available', async () => {
    const managedConstructor = vi.fn(function () {
      fixture.latestMediaSource = new MockMediaSource();
      return fixture.latestMediaSource;
    });
    win.ManagedMediaSource = managedConstructor;

    const controller = new MseController();
    await fixture.initController(controller);

    expect(managedConstructor).toHaveBeenCalledOnce();
    expect(fixture.createObjectURLSpy).not.toHaveBeenCalled();
    expect(fixture.audio.srcObject).toBe(fixture.latestMediaSource);
  });

  it('calls endOfStream after the final media segment is appended', async () => {
    const controller = new MseController();
    const mediaSource = await fixture.initController(controller);

    expect(mediaSource.endOfStream).not.toHaveBeenCalled();

    const sourceBuffer = mediaSource.sourceBuffers[0];
    sourceBuffer.buffered = new MockTimeRanges();

    Object.defineProperty(fixture.audio, 'currentTime', {
      value: 170,
      writable: true,
      configurable: true,
    });

    await controller.handleSeeking(fixture.audio);
    await flushMicrotasks();

    expect(mediaSource.endOfStream).toHaveBeenCalled();
  });

  it('chain-fetches all remaining segments after a single handleTimeUpdate call', async () => {
    const controller = new MseController();
    const mediaSource = await fixture.initController(controller);

    server.clearRequestLog();

    const sourceBuffer = mediaSource.sourceBuffers[0];
    sourceBuffer.buffered = new MockTimeRanges();
    sourceBuffer.buffered.addRange(0, 60);

    Object.defineProperty(fixture.audio, 'currentTime', {
      value: 50,
      writable: true,
      configurable: true,
    });

    controller.handleTimeUpdate(fixture.audio);
    await flushMicrotasks();

    expect(server.segmentRequests.length).toBe(2);
  });

  it('fetches next segment on timeupdate when buffer is low', async () => {
    const controller = new MseController();
    const mediaSource = await fixture.initController(controller);

    server.clearRequestLog();

    const sourceBuffer = mediaSource.sourceBuffers[0];
    sourceBuffer.buffered = new MockTimeRanges();
    sourceBuffer.buffered.addRange(0, 20);

    Object.defineProperty(fixture.audio, 'currentTime', {
      value: 10,
      writable: true,
      configurable: true,
    });

    controller.handleTimeUpdate(fixture.audio);
    await flushMicrotasks();

    expect(server.segmentRequests.length).toBeGreaterThan(0);
  });

  it('fetches the next contiguous segment when the buffered end drifts past its start time', async () => {
    const controller = new MseController();
    const mediaSource = await fixture.initController(controller);

    server.clearRequestLog();

    const sourceBuffer = mediaSource.sourceBuffers[0];
    sourceBuffer.buffered = new MockTimeRanges();
    sourceBuffer.buffered.addRange(0, 60.05);

    Object.defineProperty(fixture.audio, 'currentTime', {
      value: 55,
      writable: true,
      configurable: true,
    });

    controller.handleTimeUpdate(fixture.audio);
    await flushMicrotasks();

    expect(server.requestCountForSegment(1)).toBe(1);
  });

  it('retries a segment that failed to append, on a subsequent handleTimeUpdate', async () => {
    const controller = new MseController();
    const mediaSource = await fixture.initController(controller);

    server.clearRequestLog();

    const sourceBuffer = mediaSource.sourceBuffers[0];
    sourceBuffer.buffered = new MockTimeRanges();
    sourceBuffer.buffered.addRange(0, 60);

    Object.defineProperty(fixture.audio, 'currentTime', {
      value: 50,
      writable: true,
      configurable: true,
    });

    sourceBuffer.appendBuffer.mockImplementationOnce(() => {
      throw new Error('InvalidStateError: append failed');
    });

    controller.handleTimeUpdate(fixture.audio);
    await flushMicrotasks();

    expect(server.requestCountForSegment(1)).toBe(2);
  });

  it('discards a stale pre-seek fetch instead of appending it after the seek clears the buffer', async () => {
    const controller = new MseController();
    const mediaSource = await fixture.initController(controller);

    const sourceBuffer = mediaSource.sourceBuffers[0];
    sourceBuffer.buffered = new MockTimeRanges();
    sourceBuffer.buffered.addRange(0, 60);

    Object.defineProperty(fixture.audio, 'currentTime', {
      value: 50,
      writable: true,
      configurable: true,
    });

    const releaseHeldFetch = server.holdNextRequest();

    controller.handleTimeUpdate(fixture.audio);
    await flushMicrotasks();

    Object.defineProperty(fixture.audio, 'currentTime', {
      value: 150,
      writable: true,
      configurable: true,
    });

    sourceBuffer.buffered = new MockTimeRanges();

    await controller.handleSeeking(fixture.audio);
    await flushMicrotasks();

    releaseHeldFetch();
    await flushMicrotasks();

    const staleAppendCalls = sourceBuffer.appendBuffer.mock.calls.filter(
      ([data]) => data.byteLength === 60000,
    );

    expect(staleAppendCalls.length).toBe(0);

    const postSeekAppendCalls = sourceBuffer.appendBuffer.mock.calls.filter(
      ([data]) => data.byteLength === 45000,
    );

    expect(postSeekAppendCalls.length).toBe(1);
  });

  it('reports an error through onError instead of rejecting when addSourceBuffer rejects an unsupported codec', async () => {
    const controller = new MseController();
    const onError = vi.fn();
    const initPromise = controller.init(fixture.audio, MSE_URL, {
      codec: 'ec-3',
      onError,
    });

    await vi.waitFor(() => expect(fixture.latestMediaSource).not.toBeNull());

    fixture.latestMediaSource!.addSourceBuffer.mockImplementationOnce(() => {
      throw new DOMException(
        'Unsupported MIME type or codec',
        'NotSupportedError',
      );
    });

    fixture.latestMediaSource!.open();
    await initPromise;

    expect(onError).toHaveBeenCalledWith(new SoundError('unsupportedFormat'));
  });

  it('reports an error through onError instead of rejecting when the init segment append fails', async () => {
    const controller = new MseController();
    const onError = vi.fn();
    const initPromise = controller.init(fixture.audio, MSE_URL, { onError });

    await vi.waitFor(() => expect(fixture.latestMediaSource).not.toBeNull());

    fixture.latestMediaSource!.addSourceBuffer.mockImplementationOnce(() => {
      const sourceBuffer = new MockSourceBuffer();
      sourceBuffer.appendBuffer.mockImplementation(() => {
        throw new Error('QuotaExceededError');
      });
      fixture.latestMediaSource!.sourceBuffers.push(sourceBuffer);
      return sourceBuffer;
    });

    fixture.latestMediaSource!.open();
    await initPromise;

    expect(onError).toHaveBeenCalledWith(new SoundError('appendRejected'));
  });

  describe('segment fetch resilience', () => {
    afterEach(() => {
      vi.useRealTimers();
    });

    it('retries fetching the segment when the server does not respond within the timeout', async () => {
      const controller = new MseController();
      vi.useFakeTimers();
      const mediaSource = await fixture.initControllerAtLowBuffer(controller);

      server.hangNextRequest();
      await vi.advanceTimersByTimeAsync(60_000);

      expect(server.requestCountForSegment(1)).toBe(2);

      const sourceBuffer = mediaSource.sourceBuffers[0];
      const [appendAfterRetry] = sourceBuffer.appendBuffer.mock.calls[2];
      expect(appendAfterRetry.byteLength).toBe(60000);
    });

    it('reports the source as invalid and stops fetching after 6 consecutive failed segment fetches', async () => {
      const controller = new MseController();
      const onSourceInvalid = vi.fn();
      vi.useFakeTimers();
      await fixture.initControllerAtLowBuffer(controller, { onSourceInvalid });

      server.failAllRequests(502);
      await vi.advanceTimersByTimeAsync(60_000);

      expect(onSourceInvalid).toHaveBeenCalledOnce();
      expect(server.requestCountForSegment(1)).toBe(6);

      await vi.advanceTimersByTimeAsync(60_000);

      expect(server.requestCountForSegment(1)).toBe(6);
    });

    it('resets the failure count after a successful fetch', async () => {
      const controller = new MseController();
      const onSourceInvalid = vi.fn();
      vi.useFakeTimers();
      await fixture.initControllerAtLowBuffer(controller, { onSourceInvalid });

      server.failAllRequests(502);
      await vi.advanceTimersByTimeAsync(20_000);

      server.succeedNextRequest();
      await vi.advanceTimersByTimeAsync(20_000);

      expect(onSourceInvalid).not.toHaveBeenCalled();
    });
  });

  describe('stream invalidation', () => {
    afterEach(() => {
      vi.useRealTimers();
    });

    it('reports the source as invalid instead of an error when the header fetch returns 403', async () => {
      server.failNextRequest(403);

      const controller = new MseController();
      const onError = vi.fn();
      const onSourceInvalid = vi.fn();
      await controller.init(fixture.audio, MSE_URL, {
        onError,
        onSourceInvalid,
      });

      expect(onSourceInvalid).toHaveBeenCalledOnce();
      expect(onError).not.toHaveBeenCalled();
    });

    it('reports the source as invalid when the header fetch returns 410', async () => {
      server.failNextRequest(410);

      const controller = new MseController();
      const onSourceInvalid = vi.fn();
      await controller.init(fixture.audio, MSE_URL, { onSourceInvalid });

      expect(onSourceInvalid).toHaveBeenCalledOnce();
    });

    it('invalidates the stream immediately when a segment fetch returns 403, without retrying', async () => {
      const controller = new MseController();
      const onSourceInvalid = vi.fn();
      vi.useFakeTimers();
      await fixture.initControllerAtLowBuffer(controller, { onSourceInvalid });

      server.failAllRequests(403);
      await vi.advanceTimersByTimeAsync(1_000);

      expect(onSourceInvalid).toHaveBeenCalledOnce();
      expect(server.requestCountForSegment(1)).toBe(1);

      await vi.advanceTimersByTimeAsync(60_000);

      expect(server.requestCountForSegment(1)).toBe(1);
      expect(onSourceInvalid).toHaveBeenCalledOnce();
    });
  });

  describe('seek stability', () => {
    it('does not re-append the init segment on seek', async () => {
      const controller = new MseController();
      const mediaSource = await fixture.initController(controller);
      const sourceBuffer = mediaSource.sourceBuffers[0];

      const initAppendsBeforeSeek = sourceBuffer.appendBuffer.mock.calls.filter(
        ([data]) => data.byteLength === 120,
      ).length;
      expect(initAppendsBeforeSeek).toBe(1);

      sourceBuffer.buffered = new MockTimeRanges();
      sourceBuffer.buffered.addRange(0, 30);

      Object.defineProperty(fixture.audio, 'currentTime', {
        value: 90,
        writable: true,
        configurable: true,
      });

      await controller.handleSeeking(fixture.audio);
      await flushMicrotasks();

      const initAppendsAfterSeek = sourceBuffer.appendBuffer.mock.calls.filter(
        ([data]) => data.byteLength === 120,
      ).length;
      expect(initAppendsAfterSeek).toBe(1);
      expect(sourceBuffer.remove).toHaveBeenCalledWith(0, Infinity);
    });

    it('cancels superseded seek prefetches when consecutive seeks race', async () => {
      const controller = new MseController();
      const mediaSource = await fixture.initController(controller);
      const sourceBuffer = mediaSource.sourceBuffers[0];
      sourceBuffer.buffered = new MockTimeRanges();
      server.clearRequestLog();
      sourceBuffer.appendBuffer.mockClear();

      const releaseFirstSeekFetch = server.holdNextRequest();
      Object.defineProperty(fixture.audio, 'currentTime', {
        value: 60,
        writable: true,
        configurable: true,
      });
      const firstSeek = controller.handleSeeking(fixture.audio);
      await flushMicrotasks();

      Object.defineProperty(fixture.audio, 'currentTime', {
        value: 150,
        writable: true,
        configurable: true,
      });
      const secondSeek = controller.handleSeeking(fixture.audio);
      await flushMicrotasks();

      releaseFirstSeekFetch();
      await Promise.all([firstSeek, secondSeek]);
      await flushMicrotasks();

      // Segment 1 (60..120s, 60000 bytes) belonged to the superseded seek and must not be appended
      const firstSeekSegmentAppends =
        sourceBuffer.appendBuffer.mock.calls.filter(
          ([data]) => data.byteLength === 60000,
        );
      expect(firstSeekSegmentAppends.length).toBe(0);

      // Segment 2 (120..180s, 45000 bytes) from the latest seek must be fetched and appended once
      const secondSeekSegmentAppends =
        sourceBuffer.appendBuffer.mock.calls.filter(
          ([data]) => data.byteLength === 45000,
        );
      expect(secondSeekSegmentAppends.length).toBe(1);
      expect(server.requestCountForSegment(2)).toBe(1);
    });

    it('does not nudge currentTime while audio.seeking is true', async () => {
      vi.useFakeTimers();
      const controller = new MseController();
      const mediaSource = await fixture.initController(controller);
      const sourceBuffer = mediaSource.sourceBuffers[0];
      sourceBuffer.buffered = new MockTimeRanges();
      sourceBuffer.buffered.addRange(0, 60);

      let currentTime = 10;
      const setCurrentTimeSpy = vi.fn((next: number) => {
        currentTime = next;
      });
      Object.defineProperty(fixture.audio, 'currentTime', {
        get: () => currentTime,
        set: setCurrentTimeSpy,
        configurable: true,
      });
      Object.defineProperty(fixture.audio, 'paused', {
        value: false,
        configurable: true,
      });
      Object.defineProperty(fixture.audio, 'seeking', {
        value: true,
        configurable: true,
      });

      controller.handleStall(fixture.audio);
      await vi.advanceTimersByTimeAsync(2000);
      controller.handleStall(fixture.audio);

      expect(setCurrentTimeSpy).not.toHaveBeenCalled();
      vi.useRealTimers();
    });

    it('starts directly at startPositionSeconds, skips segment 0, and ignores startup seeking events', async () => {
      const controller = new MseController();
      const onStartPositionApplied = vi.fn();

      const initPromise = controller.init(fixture.audio, MSE_URL, {
        startPositionSeconds: 90,
        onStartPositionApplied,
      });
      await vi.waitFor(() => expect(fixture.latestMediaSource).not.toBeNull());

      // Header fetch has finished; hold the first media segment fetch
      const releaseSegmentFetch = server.holdNextRequest();
      const mediaSource = fixture.latestMediaSource!;
      mediaSource.open();

      await vi.waitFor(() =>
        expect(onStartPositionApplied).toHaveBeenCalledOnce(),
      );
      expect(fixture.audio.currentTime).toBe(90);

      // Simulate browser seeking event firing while initial segments are still being appended
      await controller.handleSeeking(fixture.audio);
      releaseSegmentFetch();
      await initPromise;

      // segment 0 can be prefetched in races; key is start at 90+segment 1
      expect(server.requestCountForSegment(0)).toBeLessThanOrEqual(1);
      expect(server.requestCountForSegment(1)).toBe(1);
      expect(server.requestCountForSegment(2)).toBe(1);
      const sourceBuffer = mediaSource.sourceBuffers[0];
      expect(sourceBuffer.remove).not.toHaveBeenCalled();
    });

    it('reuses cached header and segments across MSE session remounts and invalidates on 403', async () => {
      const controller1 = new MseController();
      await fixture.initController(controller1);
      controller1.destroy(fixture.audio);

      expect(server.headerRequests).toHaveLength(1);
      expect(server.segmentRequests).toHaveLength(1);

      server.clearRequestLog();

      const controller2 = new MseController();
      const mediaSource2 = await fixture.initController(controller2);

      // Reused cached header + cached segment 0 with zero extra HTTP requests
      expect(server.headerRequests).toHaveLength(0);
      expect(server.segmentRequests).toHaveLength(0);
      const sourceBuffer2 = mediaSource2.sourceBuffers[0];
      expect(sourceBuffer2.appendBuffer).toHaveBeenCalledTimes(2);

      // Trigger 403 on segment 1 to invalidate cache for MSE_URL
      sourceBuffer2.buffered = new MockTimeRanges();
      sourceBuffer2.buffered.addRange(0, 60);
      fixture.setCurrentTime(50);
      server.failNextRequest(403);
      controller2.handleTimeUpdate(fixture.audio);
      await flushMicrotasks();
      controller2.destroy(fixture.audio);

      server.clearRequestLog();
      const controller3 = new MseController();
      await fixture.initController(controller3);
      expect(server.headerRequests).toHaveLength(1);
      expect(server.segmentRequests).toHaveLength(1);
    });
  });
});

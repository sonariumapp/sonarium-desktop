import { LoggerProvider } from '../LoggerProvider';
import { BufferOperationQueue } from './BufferOperationQueue';
import { GapJumpController } from './GapJumpController';
import { MediaSourceAttachment } from './MediaSourceAttachment';
import { MseStreamCache } from './MseStreamCache';
import { RetryPolicy } from './RetryPolicy';
import { RangeFetchFailure, SegmentFetcher } from './SegmentFetcher';
import { SegmentTimeline } from './SegmentTimeline';

const LOOKAHEAD_SECONDS = 30;
const SEEK_PREFETCH_COUNT = 3;

export type MseSessionParts = {
  attachment: MediaSourceAttachment;
  sourceBuffer: SourceBuffer;
  bufferQueue: BufferOperationQueue;
  timeline: SegmentTimeline;
  initSegment?: Uint8Array;
  fetcher: SegmentFetcher;
  url?: string;
  cache?: MseStreamCache;
  onSourceInvalid?: () => void;
};

export class MseSession {
  private readonly attachment: MediaSourceAttachment;
  private readonly sourceBuffer: SourceBuffer;
  private readonly bufferQueue: BufferOperationQueue;
  private readonly timeline: SegmentTimeline;
  private readonly fetcher: SegmentFetcher;
  private readonly url?: string;
  private readonly cache?: MseStreamCache;
  private readonly onSourceInvalid?: () => void;

  private readonly abortController = new AbortController();
  private fetchAbortController = new AbortController();
  private readonly retryPolicy = new RetryPolicy();
  private readonly gapJump = new GapJumpController();
  private isStarting = false;
  private isFetching = false;
  private isSeeking = false;
  private seekGeneration = 0;

  constructor(parts: MseSessionParts) {
    this.attachment = parts.attachment;
    this.sourceBuffer = parts.sourceBuffer;
    this.bufferQueue = parts.bufferQueue;
    this.timeline = parts.timeline;
    this.fetcher = parts.fetcher;
    this.url = parts.url;
    this.cache = parts.cache;
    this.onSourceInvalid = parts.onSourceInvalid;
  }

  private get signal(): AbortSignal {
    return this.abortController.signal;
  }

  async start(
    audio: HTMLAudioElement,
    startPositionSeconds?: number,
    onStartPositionApplied?: () => void,
  ): Promise<void> {
    if (this.timeline.isEmpty) {
      onStartPositionApplied?.();
      this.gapJump.start(audio, this.sourceBuffer, () =>
        this.onTimeUpdate(audio),
      );
      return;
    }

    const hasStartPos =
      startPositionSeconds !== undefined &&
      Number.isFinite(startPositionSeconds) &&
      startPositionSeconds > 0;

    if (!hasStartPos) {
      onStartPositionApplied?.();
      await this.fetchAndAppendSegment(0);
      if (!this.signal.aborted) {
        this.gapJump.start(audio, this.sourceBuffer, () =>
          this.onTimeUpdate(audio),
        );
      }
      return;
    }

    const clampedStart = Math.min(
      startPositionSeconds,
      Math.max(0, this.timeline.durationSeconds - 0.1),
    );
    const rawIndex = this.timeline.segmentIndexForTime(clampedStart);
    const targetIndex = rawIndex !== -1 ? rawIndex : this.timeline.length - 1;
    const initialIndices = [...Array(SEEK_PREFETCH_COUNT).keys()]
      .map((offset) => targetIndex + offset)
      .filter((index) => this.timeline.contains(index));

    const generation = this.seekGeneration;
    this.isStarting = true;
    try {
      // Set audio.currentTime BEFORE appending segments so seeking into
      // segment 0 (e.g. t=5s) never triggers canplay/play at t=0 first.
      audio.currentTime = clampedStart;
      onStartPositionApplied?.();
      await this.fetchSegmentsSequentially(initialIndices, generation);
    } finally {
      this.isStarting = false;
    }

    if (!this.signal.aborted) {
      this.gapJump.start(audio, this.sourceBuffer, () =>
        this.onTimeUpdate(audio),
      );
      this.onTimeUpdate(audio);
    }
  }

  dispose(): void {
    this.gapJump.stop();
    this.abortController.abort();
    this.fetchAbortController.abort();
  }

  onStall(audio: HTMLAudioElement): void {
    this.gapJump.poll(audio, this.sourceBuffer.buffered);
  }

  onTimeUpdate(audio: HTMLAudioElement): void {
    if (
      this.signal.aborted ||
      this.retryPolicy.isWaitingToRetry ||
      this.isStarting ||
      this.isFetching ||
      this.isSeeking ||
      audio.seeking
    ) {
      return;
    }

    const nextIndex = this.nextSegmentIndexToBuffer(audio.currentTime);
    if (nextIndex === -1) {
      return;
    }

    const generation = this.seekGeneration;
    this.isFetching = true;
    this.fetchAndAppendSegment(nextIndex, generation).finally(() => {
      if (this.seekGeneration === generation) {
        this.isFetching = false;
        this.onTimeUpdate(audio);
      }
    });
  }

  async onSeeking(audio: HTMLAudioElement): Promise<void> {
    if (this.signal.aborted || this.timeline.isEmpty || this.isStarting) {
      return;
    }

    const seekTime = audio.currentTime;
    const targetIndex = this.timeline.segmentIndexForTime(seekTime);
    const alreadyBuffered = this.isTimeBuffered(seekTime);
    if (!this.isSeeking && (targetIndex === -1 || alreadyBuffered)) {
      return;
    }

    this.seekGeneration += 1;
    const generation = this.seekGeneration;
    this.isFetching = false;
    this.fetchAbortController.abort();
    this.fetchAbortController = new AbortController();

    if (targetIndex === -1 || alreadyBuffered) {
      this.isSeeking = false;
      return;
    }

    this.isSeeking = true;

    try {
      await this.bufferQueue.enqueue(() => {
        if (this.signal.aborted || this.seekGeneration !== generation) {
          return;
        }
        if (this.sourceBuffer.buffered.length > 0) {
          this.sourceBuffer.remove(0, Infinity);
        }
      });

      if (this.signal.aborted || this.seekGeneration !== generation) {
        return;
      }

      this.timeline.clearFetched();

      const prefetchIndices = [...Array(SEEK_PREFETCH_COUNT).keys()]
        .map((offset) => targetIndex + offset)
        .filter((index) => this.timeline.contains(index));

      await this.fetchSegmentsSequentially(prefetchIndices, generation);
    } catch {
      return;
    } finally {
      if (this.seekGeneration === generation) {
        this.isSeeking = false;
      }
    }
  }

  private nextSegmentIndexToBuffer(currentTime: number): number {
    const { buffered } = this.sourceBuffer;
    if (buffered.length === 0) {
      return -1;
    }

    const rangeIndex = this.findBufferedRangeIndex(buffered, currentTime);
    const bufferedEnd =
      rangeIndex !== -1
        ? buffered.end(rangeIndex)
        : buffered.end(buffered.length - 1);
    if (bufferedEnd >= currentTime + LOOKAHEAD_SECONDS) {
      return -1;
    }

    return this.timeline.nextUnfetchedIndex(bufferedEnd);
  }

  private findBufferedRangeIndex(buffered: TimeRanges, time: number): number {
    for (let i = 0; i < buffered.length; i++) {
      if (time >= buffered.start(i) - 0.5 && time <= buffered.end(i) + 0.5) {
        return i;
      }
    }
    return -1;
  }

  private isTimeBuffered(time: number): boolean {
    const { buffered } = this.sourceBuffer;
    return [...Array(buffered.length).keys()].some(
      (index) => time >= buffered.start(index) && time < buffered.end(index),
    );
  }

  private async fetchSegmentsSequentially(
    indices: number[],
    generation = this.seekGeneration,
  ): Promise<void> {
    const [head, ...rest] = indices;
    if (
      head === undefined ||
      this.signal.aborted ||
      this.seekGeneration !== generation
    ) {
      return;
    }

    await this.fetchAndAppendSegment(head, generation);
    await this.fetchSegmentsSequentially(rest, generation);
  }

  private async fetchAndAppendSegment(
    segmentIndex: number,
    generation = this.seekGeneration,
  ): Promise<void> {
    const { timeline } = this;

    if (
      this.signal.aborted ||
      this.seekGeneration !== generation ||
      !timeline.contains(segmentIndex) ||
      timeline.isFetched(segmentIndex)
    ) {
      return;
    }

    timeline.markFetched(segmentIndex);

    const appended = await this.fetchAndAppend(segmentIndex, generation);
    if (!appended) {
      if (this.seekGeneration === generation) {
        timeline.unmarkFetched(segmentIndex);
      }
      return;
    }

    if (
      this.seekGeneration === generation &&
      timeline.isFinal(segmentIndex) &&
      !this.sourceBuffer.updating
    ) {
      this.attachment.endStream();
    }
  }

  private async fetchAndAppend(
    segmentIndex: number,
    generation = this.seekGeneration,
  ): Promise<boolean> {
    const segment = this.timeline.get(segmentIndex);
    const cachedBytes = this.url
      ? (this.cache?.getSegment(this.url, segment.startByte, segment.endByte) ??
        null)
      : null;

    let bytes: Uint8Array;
    if (cachedBytes) {
      bytes = cachedBytes;
    } else {
      const result = await this.fetcher.fetchRange(
        segment.startByte,
        segment.endByte,
        this.fetchAbortController.signal,
      );
      if (result.kind !== 'ok') {
        if (result.kind !== 'aborted' && this.seekGeneration === generation) {
          this.reportFetchFailure(segmentIndex, result);
        }
        return false;
      }

      if (this.signal.aborted || this.seekGeneration !== generation) {
        return false;
      }

      this.retryPolicy.onFetchSucceeded();
      bytes = result.bytes;
    }

    let appended = false;
    try {
      await this.bufferQueue.enqueue(() => {
        if (this.signal.aborted || this.seekGeneration !== generation) {
          return;
        }
        this.sourceBuffer.appendBuffer(bytes.slice().buffer);
        appended = true;
      });
    } catch {
      return false;
    }

    if (
      !appended ||
      this.signal.aborted ||
      this.seekGeneration !== generation
    ) {
      return false;
    }

    if (!cachedBytes && this.url) {
      this.cache?.setSegment(
        this.url,
        segment.startByte,
        segment.endByte,
        bytes,
      );
    }

    return true;
  }

  private reportFetchFailure(
    segmentIndex: number,
    failure: RangeFetchFailure,
  ): void {
    if (this.signal.aborted) {
      return;
    }

    const { fatal, message } = this.retryPolicy.onFetchFailed(
      segmentIndex,
      failure,
    );
    void LoggerProvider.get().warn(message);

    if (fatal) {
      if (this.url) {
        this.cache?.invalidateUrl(this.url);
      }
      this.onSourceInvalid?.();
      this.abortController.abort();
    }
  }
}

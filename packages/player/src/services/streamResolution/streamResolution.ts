import type { QueueItem, StreamCandidate } from '@nuclearplayer/model';
import { stripResolutionState } from '@nuclearplayer/model';

import { useDownloadStore } from '../../stores/downloadStore';
import { useQueueStore } from '../../stores/queue/queueStore';
import { useSoundStore } from '../../stores/soundStore';
import { recordDiagnosticFailure } from '../diagnostics';
import { playbackManager } from '../playback';
import {
  getStreamServerInfo,
  isLoopbackStreamServerUrl,
  streamServerUrl,
  withCurrentStreamServerAuth,
} from '../streamServer';
import { AudioSourceFactory } from './audioSource';
import {
  ItemStreamResolver,
  StreamResolutionError,
} from './itemStreamResolver';
import { isOfflineBypassed } from './offlineBypass';
import { prefetchUpcomingStreams } from './streamPrefetcher';

const isPlayableLocalUrl = (url: string): boolean =>
  url.startsWith('blob:') ||
  url.startsWith('data:') ||
  url.startsWith('file:') ||
  url.startsWith('tauri:') ||
  url.startsWith('asset:') ||
  // Imported local files are copied into app storage and served by the
  // in-process stream server, so they survive a restart.
  url.startsWith('http://127.0.0.1:') ||
  url.startsWith('http://localhost:');

export type ResolveOptions = {
  autoPlay: boolean;
  startPositionSeconds?: number;
};

export class StreamResolution {
  private activeController: AbortController | null = null;
  private activeItemId: string | null = null;

  constructor(private readonly audioSourceFactory = new AudioSourceFactory()) {}

  async resolve(item: QueueItem, options: ResolveOptions): Promise<void> {
    const signal = this.supersedeActiveResolution(item.id);
    const { updateItemState } = useQueueStore.getState();
    playbackManager.beginTrackLoad();

    if (options.autoPlay) {
      useSoundStore.getState().stop();
      useSoundStore.getState().setSrc(null);
    }
    updateItemState(item.id, { status: 'loading', error: undefined });

    // Check if track is downloaded locally for instant offline playback. The
    // store verifies the file first, so stale metadata never becomes a silent
    // 404 or a format error.
    const downloaded = !isOfflineBypassed(item.id)
      ? await useDownloadStore.getState().getPlayableDownload(item.track)
      : undefined;
    if (downloaded) {
      try {
        const localUrl = await streamServerUrl(
          `/local/${encodeURIComponent(downloaded.fileName)}`,
        );
        if (!signal.aborted) {
          const localBaseStream = {
            url: localUrl,
            protocol: 'http' as const,
            durationMs: downloaded.durationMs,
            container: downloaded.container,
            codec: downloaded.codec,
          };
          let nextTrack = item.track;
          if (!nextTrack.artwork && downloaded.artworkUrl) {
            nextTrack = {
              ...nextTrack,
              artwork: {
                items: [{ url: downloaded.artworkUrl, purpose: 'cover' }],
              },
            };
          }
          if (!nextTrack.replayGain && downloaded.replayGain) {
            nextTrack = { ...nextTrack, replayGain: downloaded.replayGain };
          }
          if (
            item.track.streamCandidates &&
            item.track.streamCandidates.length > 0
          ) {
            const [head, ...rest] = item.track.streamCandidates;
            nextTrack = {
              ...nextTrack,
              streamCandidates: [
                head.stream
                  ? head
                  : {
                      ...head,
                      failed: false,
                      stream: { ...localBaseStream, source: head.source },
                    },
                ...rest,
              ],
            };
          } else if (downloaded.streamId) {
            const candidateSource = {
              provider: downloaded.provider || 'youtube',
              id: downloaded.streamId,
            };
            nextTrack = {
              ...nextTrack,
              streamCandidates: [
                {
                  id: downloaded.streamId,
                  title: downloaded.candidateTitle || item.track.title,
                  durationMs: downloaded.durationMs,
                  failed: false,
                  source: candidateSource,
                  stream: { ...localBaseStream, source: candidateSource },
                },
              ],
            };
          }
          if (nextTrack !== item.track) {
            updateItemState(item.id, { track: nextTrack });
          }
          updateItemState(item.id, { status: 'success' });
          this.activeItemId = null;
          playbackManager.startTrack(
            { ...item, track: nextTrack },
            {
              url: localUrl,
              protocol: 'http',
              startPositionSeconds: options.startPositionSeconds,
            },
            { autoPlay: options.autoPlay },
          );
          return;
        }
      } catch {
        // Fall through to online resolution if local stream server failed
      }
    }

    // Local/blob tracks don't need a streaming provider
    const localCandidate = item.track.streamCandidates?.find(
      (c) =>
        !c.failed &&
        c.stream?.url &&
        (c.stream.url.startsWith('blob:') ||
          c.stream.url.startsWith('data:') ||
          c.stream.url.startsWith('file:') ||
          c.stream.url.startsWith('tauri:') ||
          c.stream.url.startsWith('asset:')),
    );
    if (localCandidate?.stream?.url) {
      updateItemState(item.id, { status: 'success' });
      this.activeItemId = null;
      playbackManager.startTrack(
        item,
        {
          url: localCandidate.stream.url,
          protocol: localCandidate.stream.protocol,
          mimeType: localCandidate.stream.mimeType,
          startPositionSeconds: options.startPositionSeconds,
        },
        { autoPlay: options.autoPlay },
      );
      return;
    }

    // Imported local files carry their playable URL in localFile when the
    // queue item was rebuilt from disk or an M3U playlist.
    let localFileUrl = item.track.localFile?.fileUri;
    if (localFileUrl && isLoopbackStreamServerUrl(localFileUrl)) {
      // The stream server can bind a different port and rotates its auth
      // token on every launch.
      try {
        const info = await getStreamServerInfo();
        localFileUrl = withCurrentStreamServerAuth(localFileUrl, info);
      } catch {
        // Keep the persisted URL; the candidate may still be reachable.
      }
    }
    if (localFileUrl && isPlayableLocalUrl(localFileUrl)) {
      updateItemState(item.id, { status: 'success' });
      this.activeItemId = null;
      playbackManager.startTrack(
        item,
        {
          url: localFileUrl,
          protocol: localFileUrl.startsWith('http') ? 'http' : 'file',
          startPositionSeconds: options.startPositionSeconds,
        },
        { autoPlay: options.autoPlay },
      );
      return;
    }

    // A local track without a playable local URL must not be matched against
    // streaming providers: that plays a different song with the same title.
    if (item.track.source?.provider === 'local' || item.track.localFile) {
      this.failItem(item.id, 'streaming:errors.localFileUnavailable');
      return;
    }

    try {
      const candidate = await new ItemStreamResolver(item, signal).resolve();
      await this.startPlayback(item, candidate, signal, options);
    } catch (error) {
      if (error instanceof StreamResolutionError) {
        this.failItem(item.id, error.errorKey);
        return;
      }
      if (!signal.aborted) {
        throw error;
      }
    }
  }

  async resolveWithFreshStreams(
    item: QueueItem,
    options: ResolveOptions,
  ): Promise<void> {
    // Force fresh candidate discovery on 403/stale-stream recovery.
    // Reusing stripped candidates can keep resolving the same dead URLs.
    const track = {
      ...item.track,
      streamCandidates: undefined,
    };
    useQueueStore.getState().updateItemState(item.id, { track });
    return this.resolve({ ...item, track }, options);
  }

  private async startPlayback(
    item: QueueItem,
    candidate: StreamCandidate,
    signal: AbortSignal,
    options: ResolveOptions,
  ): Promise<void> {
    const audioSource = await this.audioSourceFactory.fromCandidate(candidate);
    if (signal.aborted) {
      return;
    }

    if (options.startPositionSeconds !== undefined) {
      audioSource.startPositionSeconds = options.startPositionSeconds;
    }

    useQueueStore.getState().updateItemState(item.id, { status: 'success' });
    this.activeItemId = null;
    playbackManager.startTrack(item, audioSource, {
      autoPlay: options.autoPlay,
    });
    void prefetchUpcomingStreams();
  }

  private failItem(itemId: string, errorKey: string): void {
    const title =
      useQueueStore.getState().getItemById(itemId)?.track.title ?? '';
    recordDiagnosticFailure({
      kind: 'stream',
      code: errorKey,
      message: title ? `Stream resolution failed for "${title}"` : errorKey,
    });
    playbackManager.clearPendingPlayback(itemId);
    useQueueStore.getState().updateItemState(itemId, {
      status: 'error',
      error: errorKey,
    });
  }

  private supersedeActiveResolution(itemId: string): AbortSignal {
    const previousController = this.activeController;
    const previousItemId = this.activeItemId;
    const controller = new AbortController();
    this.activeController = controller;
    this.activeItemId = itemId;

    previousController?.abort();
    if (previousItemId && previousItemId !== itemId) {
      this.resetAbandonedItem(previousItemId);
    }
    return controller.signal;
  }

  private resetAbandonedItem(itemId: string): void {
    const { getItemById, updateItemState } = useQueueStore.getState();
    const item = getItemById(itemId);
    if (item) {
      updateItemState(itemId, {
        status: undefined,
        error: undefined,
        track: stripResolutionState(item.track),
      });
    }
  }
}

export const streamResolution = new StreamResolution();

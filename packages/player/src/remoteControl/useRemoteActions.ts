import type {
  RepeatMode,
  SearchParams,
  SearchResults,
  Track,
} from '@nuclearplayer/model';

import { useRemoteStore } from './remoteStore';
import { authHeaders, isUnauthorized } from './remoteToken';

const nextRepeatMode: Record<RepeatMode, RepeatMode> = {
  off: 'all',
  all: 'one',
  one: 'off',
};

const toRequestInit = (body?: unknown): RequestInit => {
  if (body === undefined) {
    return { method: 'POST', headers: authHeaders() };
  }
  return {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', ...authHeaders() },
    body: JSON.stringify(body),
  };
};

const post = async <Result>(path: string, body?: unknown): Promise<Result> => {
  const response = await fetch(path, toRequestInit(body));
  if (!response.ok) {
    if (isUnauthorized(response)) {
      throw new Error('unauthorized');
    }
    throw new Error(`POST ${path} failed with status ${response.status}`);
  }
  return response.json();
};

const postAction = async (path: string, body?: unknown) => {
  try {
    await post(path, body);
  } catch {
    // SSE will push corrected state
  }
};

export const useRemoteActions = () => {
  const getState = () => useRemoteStore.getState();

  const onSeekToSeconds = (seconds: number) =>
    postAction('/api/v1/playback/seek', { seconds });

  return {
    onPlayPause: () => postAction('/api/v1/playback/toggle'),
    onNext: () => postAction('/api/v1/playback/next'),
    onPrevious: () => postAction('/api/v1/playback/previous'),
    onSeek: (percent: number) => {
      const duration = getState().playback?.duration ?? 0;
      onSeekToSeconds((percent / 100) * duration);
    },
    onSeekToSeconds,
    onShuffleToggle: () => {
      const shuffle = getState().settings.shuffle;
      postAction('/api/v1/playback/shuffle', { enabled: !shuffle });
    },
    onRepeatToggle: () => {
      const repeat = getState().settings.repeat;
      postAction('/api/v1/playback/repeat', { mode: nextRepeatMode[repeat] });
    },
    onSearchTracks: (query: string) =>
      post<SearchResults>('/api/v1/search', {
        query,
        types: ['tracks'],
        limit: 10,
      } satisfies SearchParams),
    onAddToQueue: async (track: Track) => {
      const wasEmpty = (getState().queue?.items.length ?? 0) === 0;
      await postAction('/api/v1/queue/add', { tracks: [track] });
      if (wasEmpty) {
        await postAction('/api/v1/playback/play');
      }
    },
    onRemoveFromQueue: (itemId: string) =>
      postAction('/api/v1/queue/remove', { ids: [itemId] }),
  };
};

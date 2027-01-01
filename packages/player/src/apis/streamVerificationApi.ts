import { Duration } from 'luxon';
import { v4 as uuid } from 'uuid';
import { z } from 'zod';

import type { Track } from '@nuclearplayer/model';

import {
  deviceTokenStore,
  getBackendBaseUrl,
  isBackendApiEnabled,
} from '../services/backendApi';
import { httpHost } from '../services/httpHost';
import { Logger } from '../services/logger';
import { providersHost } from '../services/providersHost';
import { getSetting, useSettingsStore } from '../stores/settingsStore';

const TopStreamSchema = z
  .object({
    stream_id: z.string(),
    score: z.number(),
    self_verified: z.boolean().default(false),
  })
  .transform((wire) => ({
    streamId: wire.stream_id,
    score: wire.score,
    selfVerified: wire.self_verified,
  }));

export type TopStream = z.infer<typeof TopStreamSchema>;

type MappingRequest = {
  artist: string;
  title: string;
  source: string;
  author_id: string;
  stream_id?: string;
};

const MAX_TOP_STREAM_CACHE_ENTRIES = 64;

class StreamVerificationApi {
  private topStreamCache = new Map<
    string,
    { topStream?: TopStream; timestamp: number }
  >();

  constructor(
    private readonly baseUrl: string,
    private readonly cacheTtlMs: number,
  ) {}

  async getTopStream(track: Track): Promise<TopStream | undefined> {
    const cacheKey = this.verificationKey(track);
    const cached = this.topStreamCache.get(cacheKey);

    if (cached && Date.now() - cached.timestamp < this.cacheTtlMs) {
      return cached.topStream;
    }

    const response = await this.request(
      'POST',
      '/mappings/top',
      this.keyFor(track),
    );
    if (response.status === 404) {
      return this.cache(cacheKey, undefined);
    }
    if (!response.ok) {
      throw new Error(
        `Stream verification API HTTP error ${response.status}: ${response.statusText}`,
      );
    }

    return this.cache(cacheKey, TopStreamSchema.parse(await response.json()));
  }

  async postStreamMapping(track: Track, streamId: string): Promise<void> {
    await this.writeMapping('PUT', track, streamId);
  }

  async deleteStreamMapping(track: Track, streamId: string): Promise<void> {
    await this.writeMapping('DELETE', track, streamId);
  }

  clearCache(): void {
    this.topStreamCache.clear();
  }

  verificationKey(track: Track): string {
    const { artist, title, source } = this.identify(track);
    return `${artist}:${title}:${source}`;
  }

  private cache(
    cacheKey: string,
    topStream: TopStream | undefined,
  ): TopStream | undefined {
    this.topStreamCache.delete(cacheKey);
    this.topStreamCache.set(cacheKey, { topStream, timestamp: Date.now() });
    while (this.topStreamCache.size > MAX_TOP_STREAM_CACHE_ENTRIES) {
      const oldestKey = this.topStreamCache.keys().next().value;
      if (oldestKey === undefined) {
        break;
      }
      this.topStreamCache.delete(oldestKey);
    }
    return topStream;
  }

  private async writeMapping(
    method: string,
    track: Track,
    streamId: string,
  ): Promise<void> {
    const response = await this.request(method, '/mappings', {
      ...this.keyFor(track),
      stream_id: streamId,
    });
    if (!response.ok) {
      throw new Error(
        `Stream verification API HTTP error ${response.status}: ${response.statusText}`,
      );
    }

    this.topStreamCache.delete(this.verificationKey(track));
  }

  private async request(
    method: string,
    path: string,
    body: MappingRequest,
  ): Promise<Response> {
    const useBackend = isBackendApiEnabled();
    const baseUrl = useBackend ? getBackendBaseUrl() : this.baseUrl;
    const url = `${baseUrl}${path}`;
    const payload = JSON.stringify(body);
    const headers: Record<string, string> = {
      'Content-Type': 'application/json',
    };
    if (useBackend) {
      const token = await deviceTokenStore.getToken();
      if (token) {
        headers.Authorization = `Bearer ${token}`;
      }
    }
    Logger.http.debug(`${method} ${url}`);

    let response: Response;
    try {
      response = await fetch(url, {
        method,
        headers,
        body: payload,
      });
    } catch (fetchError) {
      // Fallback to native Tauri/Android HTTP bridge when WebView blocks cross-origin fetch
      try {
        const nativeResp = await httpHost.fetch(url, {
          method: method as 'GET' | 'POST' | 'PUT' | 'DELETE',
          headers,
          body: payload,
        });
        const nullBody = [101, 204, 205, 304].includes(nativeResp.status);
        response = new Response(nullBody ? null : (nativeResp.body ?? null), {
          status: nativeResp.status,
          headers: nativeResp.headers,
        });
      } catch {
        throw fetchError;
      }
    }

    if (response.ok || response.status === 404) {
      Logger.http.debug(`${method} ${url} -> ${response.status}`);
    } else {
      Logger.http.warn(`${method} ${url} -> ${response.status}`);
    }

    return response;
  }

  private identify(track: Track) {
    const source = providersHost.getActive('streaming');
    if (!source) {
      throw new Error('No streaming provider is active');
    }

    return {
      artist: track.artists[0]?.name ?? '',
      title: track.title,
      source,
    };
  }

  private keyFor(track: Track): MappingRequest {
    return { ...this.identify(track), author_id: this.authorId() };
  }

  private authorId(): string {
    const stored = getSetting(
      'core.playback.streamVerificationAuthorId',
    ) as string;
    if (stored) {
      return stored;
    }

    const generated = uuid();
    useSettingsStore
      .getState()
      .setValue('core.playback.streamVerificationAuthorId', generated);
    return generated;
  }
}

export const streamVerificationApi = new StreamVerificationApi(
  'https://nuclear-tritone.fly.dev',
  Duration.fromObject({ minutes: 5 }).toMillis(),
);

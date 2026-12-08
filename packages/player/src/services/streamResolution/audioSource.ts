import { invoke } from '@tauri-apps/api/core';

import { AudioSource } from '@nuclearplayer/hifi';
import type { StreamCandidate } from '@nuclearplayer/model';

type ResolvedStream = NonNullable<StreamCandidate['stream']>;

export class AudioSourceFactory {
  private cachedStreamServerPort: number | null = null;

  async fromCandidate(candidate: StreamCandidate): Promise<AudioSource> {
    const { stream } = candidate;
    if (!stream) {
      return { url: candidate.id, protocol: 'http' };
    }

    if (stream.protocol === 'hls') {
      return { url: stream.url, protocol: 'hls' };
    }

    const isLocalUrl = this.isLocalUrl(stream.url);

    if (isLocalUrl) {
      return {
        url: stream.url,
        protocol: stream.protocol,
        mimeType: stream.mimeType,
      };
    }

    const proxyUrl = this.proxiedUrl(stream.url, await this.streamServerPort());

    const durationMs = stream.durationMs ?? candidate.durationMs;
    const mseMimeType = `audio/mp4; codecs="${stream.codec ?? 'mp4a.40.2'}"`;
    const mseCodecSupported =
      typeof MediaSource === 'undefined' ||
      typeof MediaSource.isTypeSupported !== 'function' ||
      MediaSource.isTypeSupported(mseMimeType);
    if (this.isFmp4(stream) && durationMs && mseCodecSupported) {
      return {
        url: proxyUrl,
        protocol: 'mse',
        durationSeconds: durationMs / 1000,
        codec: stream.codec,
      };
    }

    return {
      url: proxyUrl,
      protocol: stream.protocol,
      mimeType: stream.mimeType,
    };
  }

  // Exact scheme/host matching instead of substring checks: a parsed host can
  // never be spoofed by trailing content (e.g. http://asset.localhost.evil.tld).
  private isLocalUrl(raw: string): boolean {
    const localSchemes = new Set([
      'blob:',
      'data:',
      'file:',
      'tauri:',
      'asset:',
    ]);
    try {
      const url = new URL(raw);
      if (localSchemes.has(url.protocol)) {
        return true;
      }
      return url.protocol === 'http:' && url.host === 'asset.localhost';
    } catch {
      const scheme = /^([a-zA-Z][a-zA-Z0-9+.-]*):/.exec(raw)?.[1];
      return (
        scheme !== undefined && localSchemes.has(`${scheme.toLowerCase()}:`)
      );
    }
  }

  private async streamServerPort(): Promise<number> {
    if (this.cachedStreamServerPort === null) {
      this.cachedStreamServerPort = await invoke<number>('stream_server_port');
    }
    return this.cachedStreamServerPort;
  }

  // Encode the URL in base64 and proxy through the local streaming server to bypass CORS
  // Check packages/player/src-tauri/src/stream_server.rs to see how this works
  private proxiedUrl(url: string, port: number): string {
    const encoded = btoa(url)
      .replace(/\+/g, '-')
      .replace(/\//g, '_')
      .replace(/=+$/, '');
    return `http://127.0.0.1:${port}/stream/${encoded}`;
  }

  private isFmp4(stream: ResolvedStream): boolean {
    if (
      typeof navigator !== 'undefined' &&
      /Android/i.test(navigator.userAgent)
    ) {
      return false;
    }
    return (
      stream.container === 'm4a' ||
      stream.mimeType?.includes('audio/mp4') === true
    );
  }
}

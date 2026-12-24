import { useCallback, useState } from 'react';
import { toast } from 'sonner';

import type { Track } from '@nuclearplayer/model';

import {
  appendStreamAuthToken,
  getStreamServerInfo,
} from '../services/streamServer';
import { useDownloadStore } from '../stores/downloadStore';

type LocalScanResult = {
  tracks: Track[];
  scannedAtIso: string;
};

const isAndroid = () =>
  typeof navigator !== 'undefined' && /Android/i.test(navigator.userAgent);

const base64Url = (value: string): string =>
  btoa(unescape(encodeURIComponent(value)))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');

const containerFromName = (name: string): string | undefined => {
  const match = /\.([a-z0-9]+)$/i.exec(name);
  return match?.[1]?.toLowerCase();
};

export const useLocalLibraryScan = () => {
  const [isScanning, setIsScanning] = useState(false);
  const [lastResult, setLastResult] = useState<LocalScanResult | null>(null);
  const downloads = useDownloadStore((state) => state.items);
  const refreshDownloads = useDownloadStore((state) => state.loadFromDisk);

  const scan = useCallback(async (): Promise<LocalScanResult> => {
    setIsScanning(true);
    try {
      await refreshDownloads();
      // Android-focused: prefer native bridge scan when available, fall back to downloaded files.
      const bridge = window.NuclearAndroid as
        | (Window['NuclearAndroid'] & {
            scanLocalMusic?: () => string;
          })
        | undefined;

      let tracks: Track[] = [];
      if (bridge?.scanLocalMusic) {
        try {
          const raw = bridge.scanLocalMusic();
          const parsed = JSON.parse(raw) as Array<Record<string, unknown>>;
          const { port, token } = await getStreamServerInfo();
          tracks = parsed
            .filter((entry) => typeof entry.path === 'string')
            .map((entry) => {
              const path = String(entry.path);
              const fileName = String(entry.fileName ?? '');
              const url = appendStreamAuthToken(
                `http://127.0.0.1:${port}/media/${base64Url(path)}`,
                token,
              );
              const durationMs =
                typeof entry.durationMs === 'number'
                  ? entry.durationMs
                  : undefined;
              const container = containerFromName(fileName);
              const mimeType =
                typeof entry.mimeType === 'string' && entry.mimeType
                  ? entry.mimeType
                  : undefined;
              return {
                title: String(entry.title ?? 'Unknown Track'),
                artists: [
                  {
                    name: String(entry.artist ?? 'Unknown Artist'),
                    roles: ['main'],
                  },
                ],
                album: entry.album
                  ? {
                      title: String(entry.album),
                      source: { provider: 'local', id: String(entry.album) },
                    }
                  : undefined,
                durationMs,
                source: { provider: 'local', id: url },
                localFile: {
                  fileUri: url,
                  format: container?.toUpperCase(),
                },
                streamCandidates: [
                  {
                    id: url,
                    title: String(entry.title ?? 'Unknown Track'),
                    durationMs,
                    failed: false,
                    lastResolvedAtIso: new Date(
                      Date.now() + 86400000,
                    ).toISOString(),
                    source: { provider: 'local', id: url },
                    stream: {
                      url,
                      protocol: 'http' as const,
                      durationMs,
                      container,
                      mimeType,
                      source: { provider: 'local', id: url },
                    },
                  },
                ],
              } satisfies Track;
            });
        } catch {
          // Fall back to downloads below.
        }
      }

      if (tracks.length === 0) {
        tracks = Object.values(useDownloadStore.getState().items).map(
          (entry) => ({
            title: entry.title,
            artists: entry.artist
              ? entry.artist
                  .split(',')
                  .map((name) => ({ name: name.trim(), roles: ['main'] }))
              : [],
            durationMs: entry.durationMs,
            source: {
              provider: entry.provider || 'download',
              id: entry.streamId || entry.key,
            },
            localFile: entry.fileName
              ? { fileUri: `downloads/${entry.fileName}` }
              : undefined,
          }),
        );
      }

      const result: LocalScanResult = {
        tracks,
        scannedAtIso: new Date().toISOString(),
      };
      setLastResult(result);
      toast.success(`Scanned ${tracks.length} local tracks`);
      return result;
    } finally {
      setIsScanning(false);
    }
  }, [refreshDownloads]);

  return {
    isAndroid: isAndroid(),
    isScanning,
    lastResult,
    availableLocalCount: Object.keys(downloads).length,
    scan,
  };
};

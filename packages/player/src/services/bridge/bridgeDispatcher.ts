import { NuclearPluginAPI } from '@nuclearplayer/plugin-sdk';
import { apiMeta, ParamMeta } from '@nuclearplayer/plugin-sdk/mcp';

import {
  getTrackDownloadKey,
  useDownloadStore,
} from '../../stores/downloadStore';
import { useQueueStore } from '../../stores/queue/queueStore';
import { createPluginAPI } from '../plugins/createPluginAPI';
import { hydrateView, RawViewDefinition } from './hydrateView';

const bridgeApi: NuclearPluginAPI = createPluginAPI('bridge', 'Bridge');

const paramHydrators: Record<string, (value: unknown) => Promise<unknown>> = {
  RawViewDefinition: (value) => hydrateView(value as RawViewDefinition),
};

const toArgument = async (
  param: ParamMeta,
  params: Record<string, unknown>,
): Promise<unknown> => {
  const value = params[param.name];
  const hydrate = paramHydrators[param.type];
  if (!hydrate) {
    return value;
  }
  return hydrate(value);
};

const dispatchPluginApi = async (
  domain: string,
  methodName: string,
  params: Record<string, unknown>,
): Promise<unknown> => {
  const domainMeta = apiMeta[domain];
  if (!domainMeta) {
    throw new Error(
      `Unknown domain: '${domain}'. Available domains: ${Object.keys(apiMeta).join(', ')}.`,
    );
  }

  const methodMeta = domainMeta.methods[methodName];
  if (!methodMeta) {
    throw new Error(
      `Unknown method '${methodName}' in domain '${domain}'. Available methods: ${Object.keys(domainMeta.methods).join(', ')}.`,
    );
  }

  const missingParam = methodMeta.params.find(
    (param) => !param.type.endsWith('?') && params[param.name] === undefined,
  );
  if (missingParam) {
    throw new Error(
      `Missing parameter '${missingParam.name}' of ${domain}.${methodName}.`,
    );
  }

  const domainInstance = bridgeApi[domain as keyof NuclearPluginAPI];
  const fn = domainInstance[methodName as keyof typeof domainInstance] as (
    ...args: never[]
  ) => Promise<unknown>;

  const positionalArgs = await Promise.all(
    methodMeta.params.map((param: ParamMeta) => toArgument(param, params)),
  );
  return fn.apply(domainInstance, positionalArgs as never[]) ?? null;
};

const dispatchInternal = async (
  method: string,
  params: Record<string, unknown>,
): Promise<unknown> => {
  switch (method) {
    case 'Downloads.snapshot': {
      const state = useDownloadStore.getState();
      return {
        items: Object.values(state.items),
        states: Object.values(state.downloadStates).map((download) => ({
          key: getTrackDownloadKey(download.track),
          phase: download.phase,
          error: download.error ?? null,
          startedAtIso: download.startedAtIso,
          finishedAtIso: download.finishedAtIso ?? null,
          bytesReceived: download.bytesReceived ?? null,
          totalBytes: download.totalBytes ?? null,
          progress: download.progress ?? null,
          track: {
            title: download.track.title,
            artists: download.track.artists.map((artist) => artist.name),
            durationMs: download.track.durationMs ?? null,
            source: download.track.source,
          },
        })),
        batchProgress: state.batchProgress,
        isBatchDownloading: state.isBatchDownloading,
      };
    }
    case 'Downloads.downloadQueue': {
      const tracks = useQueueStore
        .getState()
        .getQueue()
        .items.map((item) => item.track);
      await useDownloadStore.getState().downloadTracks(tracks);
      return { queued: tracks.length };
    }
    case 'Downloads.cancel': {
      await useDownloadStore.getState().cancelBatch();
      return null;
    }
    case 'Downloads.clear': {
      await useDownloadStore.getState().clearAllDownloads();
      return null;
    }
    case 'Downloads.remove': {
      const key = String(params.key ?? '');
      if (!key) {
        throw new Error("Missing parameter 'key' of Downloads.remove.");
      }
      await useDownloadStore.getState().removeDownloadByKey(key);
      return null;
    }
    case 'Downloads.retry': {
      const key = String(params.key ?? '');
      if (!key) {
        throw new Error("Missing parameter 'key' of Downloads.retry.");
      }
      return useDownloadStore.getState().retryDownloadByKey(key);
    }
    default:
      return undefined;
  }
};

export const dispatch = async (
  method: string,
  params: Record<string, unknown>,
): Promise<unknown> => {
  const internal = await dispatchInternal(method, params);
  if (internal !== undefined) {
    return internal;
  }
  const [domain, methodName] = method.split('.', 2);
  return dispatchPluginApi(domain, methodName, params);
};

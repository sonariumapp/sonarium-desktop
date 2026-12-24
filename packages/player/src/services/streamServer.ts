import { invoke } from '@tauri-apps/api/core';

export type StreamServerInfo = {
  port: number;
  token: string;
};

let cachedInfo: Promise<StreamServerInfo> | null = null;

const loadInfo = async (): Promise<StreamServerInfo> => {
  const port = await invoke<number>('stream_server_port');
  let token = '';
  try {
    const value = await invoke<unknown>('stream_server_token');
    if (typeof value === 'string') {
      token = value;
    }
  } catch {
    // Older/partial dev stubs may not expose the command; the Rust server
    // still rejects unauthenticated requests (fail closed).
  }
  return { port, token };
};

export const getStreamServerInfo = (): Promise<StreamServerInfo> => {
  if (!cachedInfo) {
    const request = loadInfo();
    cachedInfo = request;
    void request.catch(() => {
      if (cachedInfo === request) {
        cachedInfo = null;
      }
    });
  }
  return cachedInfo;
};

export const resetStreamServerInfoForTests = (): void => {
  cachedInfo = null;
};

export const appendStreamAuthToken = (base: string, token: string): string => {
  if (!token) {
    return base;
  }
  return `${base}${base.includes('?') ? '&' : '?'}token=${encodeURIComponent(token)}`;
};

export const streamServerUrl = async (
  pathWithLeadingSlash: string,
): Promise<string> => {
  const { port, token } = await getStreamServerInfo();
  return appendStreamAuthToken(
    `http://127.0.0.1:${port}${pathWithLeadingSlash}`,
    token,
  );
};

export const isLoopbackStreamServerUrl = (raw: string): boolean => {
  try {
    const url = new URL(raw);
    if (
      url.protocol !== 'http:' ||
      (url.hostname !== '127.0.0.1' && url.hostname !== 'localhost')
    ) {
      return false;
    }
    return (
      url.pathname.startsWith('/stream/') ||
      url.pathname.startsWith('/local/') ||
      url.pathname.startsWith('/media/')
    );
  } catch {
    return false;
  }
};

/**
 * Rebase a persisted loopback stream-server URL onto the current port and
 * auth token. Local tracks and downloaded candidates survive restarts; the
 * server port and per-launch token do not.
 */
export const withCurrentStreamServerAuth = (
  raw: string,
  info: StreamServerInfo,
): string => {
  if (!isLoopbackStreamServerUrl(raw)) {
    return raw;
  }
  const url = new URL(raw);
  url.port = String(info.port);
  url.searchParams.delete('token');
  if (info.token) {
    url.searchParams.set('token', info.token);
  }
  return url.toString();
};

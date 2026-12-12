import type { z } from 'zod';

import { getSetting } from '../../stores/settingsStore';
import { httpHost } from '../httpHost';
import { Logger } from '../logger';
import { deviceTokenStore } from './deviceTokenStore';

export const BACKEND_API_ENABLED_SETTING = 'core.integrations.backend.enabled';
export const BACKEND_API_URL_SETTING = 'core.integrations.backend.apiUrl';
export const DEFAULT_BACKEND_API_URL =
  (
    import.meta.env as unknown as Record<string, string | undefined> | undefined
  )?.VITE_SONARIUM_API_URL?.trim() || 'http://127.0.0.1:8080';

export const isBackendApiEnabled = (): boolean =>
  getSetting(BACKEND_API_ENABLED_SETTING) === true;

export const isInsecureRemoteBackendUrl = (value: string): boolean => {
  try {
    const url = new URL(value);
    if (url.protocol !== 'http:') {
      return false;
    }
    return !(
      url.hostname === 'localhost' ||
      url.hostname === '127.0.0.1' ||
      url.hostname === '[::1]' ||
      url.hostname === '::1'
    );
  } catch {
    return false;
  }
};

const DEFAULT_TIMEOUT_MS = 15_000;

export type BackendErrorCode =
  | 'invalid_request'
  | 'unauthorized'
  | 'forbidden'
  | 'not_found'
  | 'conflict'
  | 'rate_limited'
  | 'internal'
  | 'aborted'
  | 'network'
  | 'timeout'
  | 'invalid_response';

export class BackendApiError extends Error {
  constructor(
    message: string,
    readonly status: number,
    readonly code: BackendErrorCode,
    readonly requestId?: string,
  ) {
    super(message);
    this.name = 'BackendApiError';
  }
}

export type QueryValue = string | number | boolean | null | undefined;

export type BackendRequestOptions<T> = {
  method?: 'GET' | 'POST' | 'PUT' | 'DELETE';
  query?: Record<string, QueryValue>;
  body?: unknown;
  auth?: boolean;
  optionalAuth?: boolean;
  timeoutMs?: number;
  signal?: AbortSignal;
  schema?: z.ZodType<T>;
};

const SERVER_ERROR_CODES: BackendErrorCode[] = [
  'invalid_request',
  'unauthorized',
  'forbidden',
  'not_found',
  'conflict',
  'rate_limited',
  'internal',
];

const isServerErrorCode = (value: unknown): value is BackendErrorCode =>
  typeof value === 'string' &&
  SERVER_ERROR_CODES.includes(value as BackendErrorCode);

const errorCodeForStatus = (status: number): BackendErrorCode => {
  switch (status) {
    case 400:
      return 'invalid_request';
    case 401:
      return 'unauthorized';
    case 403:
      return 'forbidden';
    case 404:
      return 'not_found';
    case 409:
      return 'conflict';
    case 429:
      return 'rate_limited';
    default:
      return status >= 500 ? 'internal' : 'invalid_request';
  }
};

export const getBackendBaseUrl = (): string => {
  const configured = getSetting(BACKEND_API_URL_SETTING);
  const value = typeof configured === 'string' ? configured.trim() : '';
  return (value || DEFAULT_BACKEND_API_URL).replace(/\/+$/, '');
};

const buildUrl = (
  path: string,
  query: Record<string, QueryValue> | undefined,
): string => {
  let url: URL;
  try {
    url = new URL(`${getBackendBaseUrl()}/${path.replace(/^\/+/, '')}`);
  } catch {
    throw new BackendApiError(
      `Invalid backend API URL: ${getBackendBaseUrl()}`,
      0,
      'invalid_request',
    );
  }

  for (const [key, value] of Object.entries(query ?? {})) {
    if (value !== undefined && value !== null) {
      url.searchParams.set(key, String(value));
    }
  }

  return url.toString();
};

const createRequestId = (): string =>
  typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
    ? crypto.randomUUID()
    : `${Date.now()}-${Math.random().toString(16).slice(2)}`;

const parseErrorResponse = (
  text: string,
  status: number,
  requestId: string,
): BackendApiError => {
  let code = errorCodeForStatus(status);
  let message = `Backend request failed with HTTP ${status}`;

  if (text) {
    try {
      const parsed: unknown = JSON.parse(text);
      if (typeof parsed === 'object' && parsed !== null && 'error' in parsed) {
        const error = parsed.error;
        if (typeof error === 'object' && error !== null) {
          const envelope = error as { code?: unknown; message?: unknown };
          if (isServerErrorCode(envelope.code)) {
            code = envelope.code;
          }
          if (typeof envelope.message === 'string' && envelope.message.trim()) {
            message = envelope.message;
          }
        }
      }
    } catch {
      // Keep the status-derived error when the body is not JSON.
    }
  }

  return new BackendApiError(message, status, code, requestId);
};

type ResponseOptions = {
  method: string;
  headers: Record<string, string>;
  body?: string;
  timeoutMs: number;
  signal?: AbortSignal;
  requestId: string;
};

const fetchResponse = async (
  url: string,
  options: ResponseOptions,
): Promise<Response> => {
  const controller = new AbortController();
  let timedOut = false;

  const timer = setTimeout(() => {
    timedOut = true;
    controller.abort();
  }, options.timeoutMs);

  const abort = () => controller.abort(options.signal?.reason);
  if (options.signal?.aborted) {
    abort();
  } else {
    options.signal?.addEventListener('abort', abort, { once: true });
  }

  try {
    return await fetch(url, {
      method: options.method,
      headers: options.headers,
      body: options.body,
      signal: controller.signal,
    });
  } catch (error) {
    if (options.signal?.aborted) {
      throw new BackendApiError(
        'Request aborted',
        0,
        'aborted',
        options.requestId,
      );
    }

    if (timedOut) {
      throw new BackendApiError(
        `Request timed out after ${options.timeoutMs}ms`,
        0,
        'timeout',
        options.requestId,
      );
    }

    // The desktop WebView blocks some cross-origin requests through CORS.
    // Retry through the native HTTP bridge before giving up.
    try {
      const native = await httpHost.fetch(url, {
        method: options.method,
        headers: options.headers,
        body: options.body,
      });
      const nullBody = [101, 204, 205, 304].includes(native.status);
      return new Response(nullBody ? null : (native.body ?? null), {
        status: native.status,
        headers: new Headers(native.headers),
      });
    } catch {
      throw new BackendApiError(
        error instanceof Error ? error.message : 'Network request failed',
        0,
        'network',
        options.requestId,
      );
    }
  } finally {
    clearTimeout(timer);
    options.signal?.removeEventListener('abort', abort);
  }
};

class BackendHttpClient {
  async request<T>(
    path: string,
    options: BackendRequestOptions<T> = {},
  ): Promise<T> {
    const {
      method = 'GET',
      query,
      body,
      auth = false,
      optionalAuth = false,
      timeoutMs = DEFAULT_TIMEOUT_MS,
      signal,
      schema,
    } = options;

    const url = buildUrl(path, query);
    const requestId = createRequestId();
    // Only send headers allowed by the backend's CORS allow_headers
    // (Content-Type, Authorization); omitting x-request-id avoids preflight failures.
    const headers: Record<string, string> = {
      Accept: 'application/json',
    };

    let payload: string | undefined;
    if (body !== undefined) {
      headers['Content-Type'] = 'application/json';
      payload = JSON.stringify(body);
    }

    if (auth || optionalAuth) {
      const token = await deviceTokenStore.getToken();
      if (!token && auth) {
        throw new BackendApiError(
          'This device is not paired with the backend',
          0,
          'unauthorized',
          requestId,
        );
      }
      if (token) {
        headers.Authorization = `Bearer ${token}`;
      }
    }

    Logger.http.debug(`${method} ${url}`);
    const response = await fetchResponse(url, {
      method,
      headers,
      body: payload,
      timeoutMs,
      signal,
      requestId,
    });
    const text = await response.text();

    if (!response.ok) {
      const error = parseErrorResponse(text, response.status, requestId);
      Logger.http.warn(
        `${method} ${url} -> ${response.status} (${error.code})`,
      );
      throw error;
    }

    Logger.http.debug(`${method} ${url} -> ${response.status}`);

    if (!text) {
      return undefined as T;
    }

    let parsed: unknown;
    try {
      parsed = JSON.parse(text);
    } catch {
      throw new BackendApiError(
        `Backend returned invalid JSON for ${path}`,
        response.status,
        'invalid_response',
        response.headers.get('x-request-id') ?? requestId,
      );
    }

    if (!schema) {
      return parsed as T;
    }

    const result = schema.safeParse(parsed);
    if (!result.success) {
      Logger.http.error(
        `Backend response validation failed for ${url}: ${result.error.issues
          .map((issue) => `${issue.path.join('.')}: ${issue.message}`)
          .join(', ')}`,
      );
      throw new BackendApiError(
        `Unexpected backend response for ${path}`,
        response.status,
        'invalid_response',
        response.headers.get('x-request-id') ?? requestId,
      );
    }

    return result.data;
  }

  get<T>(
    path: string,
    options: Omit<BackendRequestOptions<T>, 'method' | 'body'> = {},
  ): Promise<T> {
    return this.request<T>(path, { ...options, method: 'GET' });
  }

  post<T>(
    path: string,
    body: unknown,
    options: Omit<BackendRequestOptions<T>, 'method' | 'body'> = {},
  ): Promise<T> {
    return this.request<T>(path, { ...options, method: 'POST', body });
  }

  put<T>(
    path: string,
    body: unknown,
    options: Omit<BackendRequestOptions<T>, 'method' | 'body'> = {},
  ): Promise<T> {
    return this.request<T>(path, { ...options, method: 'PUT', body });
  }

  delete<T>(
    path: string,
    options: Omit<BackendRequestOptions<T>, 'method'> = {},
  ): Promise<T> {
    return this.request<T>(path, { ...options, method: 'DELETE' });
  }
}

export const backendHttp = new BackendHttpClient();

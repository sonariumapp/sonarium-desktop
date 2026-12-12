import { z } from 'zod';

import { httpHost } from '../services/httpHost';
import { Logger } from '../services/logger';

export type ApiSource = {
  name: string;
  url: (path: string) => string;
};

type SourceError = {
  source: string;
  error: unknown;
};

export class ApiClient {
  constructor(protected readonly sources: ApiSource[]) {}

  protected async fetch<T>(path: string, schema: z.ZodType<T>): Promise<T> {
    return (await this.fetchRaw(path, schema)).data;
  }

  /** Raw payload plus the parsed object, for signature checks. */
  protected async fetchRaw<T>(
    path: string,
    schema: z.ZodType<T>,
  ): Promise<{ data: T; text: string }> {
    const failures: SourceError[] = [];

    for (const source of this.sources) {
      try {
        const text = await this.fetchTextFrom(source, path);
        let data: T;
        try {
          data = schema.parse(JSON.parse(text));
        } catch (error) {
          if (error instanceof z.ZodError) {
            Logger.http.error(
              `Schema validation failed for ${path}: ${error.issues
                .map((issue) => `${issue.path.join('.')}: ${issue.message}`)
                .join(', ')}`,
            );
          }
          throw error;
        }
        return { data, text };
      } catch (error) {
        failures.push({ source: source.name, error });
        Logger.http.warn(
          `Source ${source.name} failed for ${path}: ${
            error instanceof Error ? error.message : String(error)
          }`,
        );
      }
    }

    const last = failures.at(-1)?.error;
    throw last instanceof Error
      ? last
      : new Error(`Every source failed for ${path}`);
  }

  protected async fetchText(path: string): Promise<string> {
    const failures: SourceError[] = [];
    for (const source of this.sources) {
      try {
        return await this.fetchTextFrom(source, path);
      } catch (error) {
        failures.push({ source: source.name, error });
      }
    }
    const last = failures.at(-1)?.error;
    throw last instanceof Error
      ? last
      : new Error(`Every source failed for ${path}`);
  }

  private async fetchTextFrom(
    source: ApiSource,
    path: string,
  ): Promise<string> {
    const url = new URL(source.url(path));
    url.searchParams.set('t', Date.now().toString());
    const href = url.toString();

    Logger.http.debug(`GET ${href} (${source.name})`);

    try {
      const response = await fetch(href);
      if (!response.ok) {
        Logger.http.warn(`GET ${href} -> ${response.status}`);
        throw new Error(`HTTP ${response.status}: ${response.statusText}`);
      }
      Logger.http.debug(`GET ${href} -> ${response.status}`);
      if (typeof response.text === 'function') {
        return await response.text();
      }
      // Test doubles and older polyfills only expose json().
      return JSON.stringify(await response.json());
    } catch (webviewError) {
      // WebKitGTK can refuse external https in some dev/desktop setups while
      // the native HTTP host still works. Fall back instead of hiding the
      // plugin and theme registries behind "check your internet connection".
      try {
        const native = await httpHost.fetch(href);
        if (native.status < 200 || native.status >= 300) {
          throw new Error(`HTTP ${native.status}`, { cause: webviewError });
        }
        Logger.http.debug(`GET ${href} -> ${native.status} (native)`);
        return native.body;
      } catch (nativeError) {
        // Outside the app runtime the host is unavailable; keep the original
        // webview error so callers and tests see the real failure.
        if (
          nativeError instanceof Error &&
          nativeError.message.startsWith('HTTP ')
        ) {
          throw nativeError;
        }
        throw webviewError;
      }
    }
  }
}

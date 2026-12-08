import { z } from 'zod';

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
    const failures: SourceError[] = [];

    for (const source of this.sources) {
      try {
        return await this.fetchFrom(source, path, schema);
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

  private async fetchFrom<T>(
    source: ApiSource,
    path: string,
    schema: z.ZodType<T>,
  ): Promise<T> {
    const url = new URL(source.url(path));
    url.searchParams.set('t', Date.now().toString());
    const href = url.toString();

    Logger.http.debug(`GET ${href} (${source.name})`);

    const response = await fetch(href);

    if (!response.ok) {
      Logger.http.warn(`GET ${href} -> ${response.status}`);
      throw new Error(`HTTP ${response.status}: ${response.statusText}`);
    }

    Logger.http.debug(`GET ${href} -> ${response.status}`);

    const json = await response.json();

    try {
      return schema.parse(json);
    } catch (error) {
      if (error instanceof z.ZodError) {
        Logger.http.error(
          `Schema validation failed for ${href}: ${error.issues
            .map((issue) => `${issue.path.join('.')}: ${issue.message}`)
            .join(', ')}`,
        );
      }
      throw error;
    }
  }
}

import { afterEach, describe, expect, it, vi } from 'vitest';
import { z } from 'zod';

import { ApiClient } from './ApiClient';

const schema = z.object({ ok: z.boolean() });

class TestClient extends ApiClient {
  get(path: string) {
    return this.fetch(path, schema);
  }
}

const ok = () =>
  new Response(JSON.stringify({ ok: true }), {
    status: 200,
    headers: { 'Content-Type': 'application/json' },
  });

describe('ApiClient', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('uses the next source when the first one fails', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response('nope', { status: 503 }))
      .mockResolvedValueOnce(ok());
    vi.stubGlobal('fetch', fetchMock);

    const client = new TestClient([
      { name: 'git.cafe', url: (path) => `https://git.cafe${path}` },
      { name: 'github', url: (path) => `https://github.com${path}` },
    ]);

    await expect(client.get('/plugins.json')).resolves.toEqual({ ok: true });
    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(fetchMock.mock.calls[0]?.[0]).toContain('git.cafe');
    expect(fetchMock.mock.calls[1]?.[0]).toContain('github.com');
  });

  it('keeps existing query parameters when adding a cache buster', async () => {
    const fetchMock = vi.fn().mockResolvedValueOnce(ok());
    vi.stubGlobal('fetch', fetchMock);

    const client = new TestClient([
      {
        name: 'git.cafe',
        url: (path) => {
          const url = new URL('https://git.cafe/api/raw');
          url.searchParams.set('ref', 'master');
          url.searchParams.set('path', path.replace(/^\/+/, ''));
          return url.toString();
        },
      },
    ]);

    await client.get('/plugins.json');

    const requested = new URL(fetchMock.mock.calls[0]?.[0] as string);
    expect(requested.searchParams.get('ref')).toBe('master');
    expect(requested.searchParams.get('path')).toBe('plugins.json');
    expect(requested.searchParams.get('t')).toBeTruthy();
    expect(requested.searchParams.get('?t')).toBeNull();
  });

  it('throws the last error when every source fails', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response('first', { status: 503 }))
      .mockResolvedValueOnce(new Response('second', { status: 502 }));
    vi.stubGlobal('fetch', fetchMock);

    const client = new TestClient([
      { name: 'git.cafe', url: (path) => `https://git.cafe${path}` },
      { name: 'github', url: (path) => `https://github.com${path}` },
    ]);

    await expect(client.get('/plugins.json')).rejects.toThrow('HTTP 502');
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });
});

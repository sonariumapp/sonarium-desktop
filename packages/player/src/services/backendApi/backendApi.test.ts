import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import {
  BackendApiError,
  deviceTokenStore,
  getLatestDesktopRelease,
  getLyrics,
  getSettings,
  isInsecureRemoteBackendUrl,
  putMapping,
  registerDevice,
  resolveMappings,
} from './index';

const jsonResponse = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });

const INSTANT = '2026-12-11T00:00:00Z';

describe('backendApi', () => {
  beforeEach(async () => {
    await deviceTokenStore.clearCredentials();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('builds query parameters and maps lyrics responses to camelCase', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      jsonResponse({
        artist: 'Boards of Canada',
        title: 'Roygbiv',
        source: 'lrclib',
        payload: { synced: '[00:00.00] hello' },
        fetched_at: INSTANT,
        expires_at: INSTANT,
      }),
    );
    vi.stubGlobal('fetch', fetchMock);

    const lyrics = await getLyrics('Boards of Canada', 'Roygbiv');

    expect(lyrics).toEqual({
      artist: 'Boards of Canada',
      title: 'Roygbiv',
      source: 'lrclib',
      payload: { synced: '[00:00.00] hello' },
      fetchedAt: INSTANT,
      expiresAt: INSTANT,
    });

    const requested = new URL(fetchMock.mock.calls[0]?.[0] as string);
    expect(requested.pathname).toBe('/v1/catalog/lyrics');
    expect(requested.searchParams.get('artist')).toBe('Boards of Canada');
    expect(requested.searchParams.get('title')).toBe('Roygbiv');
  });

  it('injects the stored device token for authenticated calls', async () => {
    await deviceTokenStore.saveCredentials({
      accountId: 'account-1',
      deviceId: 'device-1',
      token: 'secret-token',
    });

    const fetchMock = vi.fn().mockResolvedValue(
      jsonResponse({
        revision: 3,
        values: { 'playback.volume': 0.5 },
        updated_at: INSTANT,
      }),
    );
    vi.stubGlobal('fetch', fetchMock);

    await getSettings();

    const init = fetchMock.mock.calls[0]?.[1] as RequestInit;
    expect(init.headers).toMatchObject({
      Authorization: 'Bearer secret-token',
    });
  });

  it('parses the error envelope into a typed error', async () => {
    vi.stubGlobal(
      'fetch',
      vi
        .fn()
        .mockResolvedValue(
          jsonResponse(
            { error: { code: 'rate_limited', message: 'too many writes' } },
            429,
          ),
        ),
    );

    await expect(getLyrics('a', 'b')).rejects.toMatchObject<
      Partial<BackendApiError>
    >({
      name: 'BackendApiError',
      status: 429,
      code: 'rate_limited',
      message: 'too many writes',
    });
  });

  it('persists the token after registering a device', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      jsonResponse({
        account_id: 'account-1',
        device_id: 'device-1',
        token: 'secret-token',
      }),
    );
    vi.stubGlobal('fetch', fetchMock);

    await registerDevice({
      name: 'desktop',
      platform: 'linux',
      pairingCode: '123456',
    });

    const init = fetchMock.mock.calls[0]?.[1] as RequestInit;
    expect(init.body).toContain('"pairing_code":"123456"');
    expect(deviceTokenStore.getCached()).toEqual({
      accountId: 'account-1',
      deviceId: 'device-1',
      token: 'secret-token',
    });
  });

  it('sends { tracks } to /v1/mappings/resolve and parses array results', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValue(
        jsonResponse([
          { artist: 'A', title: 'B', source: 'yt', stream_id: 's1', score: 3 },
        ]),
      );
    vi.stubGlobal('fetch', fetchMock);

    const results = await resolveMappings([
      { artist: 'A', title: 'B', source: 'yt' },
    ]);
    expect(results).toEqual([
      {
        artist: 'A',
        title: 'B',
        source: 'yt',
        streamId: 's1',
        score: 3,
        selfVerified: undefined,
      },
    ]);
    const init = fetchMock.mock.calls[0]?.[1] as RequestInit;
    expect(JSON.parse(init.body as string)).toEqual({
      tracks: [{ artist: 'A', title: 'B', source: 'yt' }],
    });
  });

  it('omits x-request-id for CORS compatibility and attaches optional auth when paired', async () => {
    await deviceTokenStore.saveCredentials({
      accountId: 'account-1',
      deviceId: 'device-1',
      token: 'secret-token',
    });
    const fetchMock = vi
      .fn()
      .mockResolvedValue(new Response(null, { status: 201 }));
    vi.stubGlobal('fetch', fetchMock);

    await putMapping({ artist: 'A', title: 'B', source: 'yt', streamId: 's1' });

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(new URL(url).pathname).toBe('/v1/mappings');
    const headers = init.headers as Record<string, string>;
    expect(headers.Authorization).toBe('Bearer secret-token');
    expect(headers['x-request-id']).toBeUndefined();
  });

  it('requests the desktop release feed with platform and arch query params', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      jsonResponse({
        version: '1.0.0-beta.2',
        tag: 'v1.0.0-beta.2',
        prerelease: true,
        published_at: INSTANT,
        download: {
          name: 'sonarium-linux-x86_64.AppImage',
          url: 'https://cdn.sonarium.app/sonarium.AppImage',
          size: 42,
          sha256: 'abc',
        },
        assets: [
          {
            name: 'sonarium-linux-x86_64.AppImage',
            browser_download_url: 'https://cdn.sonarium.app/sonarium.AppImage',
            size: null,
          },
        ],
        checksums: { 'sonarium-linux-x86_64.AppImage': 'abc' },
      }),
    );
    vi.stubGlobal('fetch', fetchMock);

    const release = await getLatestDesktopRelease('linux', 'x86_64');

    expect(release).toEqual({
      version: '1.0.0-beta.2',
      tag: 'v1.0.0-beta.2',
      prerelease: true,
      publishedAt: INSTANT,
      download: {
        name: 'sonarium-linux-x86_64.AppImage',
        url: 'https://cdn.sonarium.app/sonarium.AppImage',
        size: 42,
        sha256: 'abc',
        platform: null,
        arch: null,
      },
      assets: [
        {
          name: 'sonarium-linux-x86_64.AppImage',
          url: 'https://cdn.sonarium.app/sonarium.AppImage',
          size: null,
          sha256: null,
          platform: null,
          arch: null,
        },
      ],
      checksums: { 'sonarium-linux-x86_64.AppImage': 'abc' },
    });

    const requested = new URL(fetchMock.mock.calls[0]?.[0] as string);
    expect(requested.pathname).toBe('/v1/releases/desktop/latest');
    expect(requested.searchParams.get('platform')).toBe('linux');
    expect(requested.searchParams.get('arch')).toBe('x86_64');
    const init = fetchMock.mock.calls[0]?.[1] as RequestInit;
    expect(
      (init.headers as Record<string, string>).Authorization,
    ).toBeUndefined();
  });

  it('accepts sparse desktop release payloads', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue(
        jsonResponse({
          tag: 'v1.0.0-beta.3',
          prerelease: null,
          download: null,
          assets: null,
        }),
      ),
    );

    const release = await getLatestDesktopRelease('windows');

    expect(release.version).toBe('');
    expect(release.tag).toBe('v1.0.0-beta.3');
    expect(release.prerelease).toBe(false);
    expect(release.download).toBeNull();
    expect(release.assets).toEqual([]);
  });

  it('flags non-loopback http URLs as insecure', () => {
    expect(isInsecureRemoteBackendUrl('http://192.168.1.5:8080')).toBe(true);
    expect(isInsecureRemoteBackendUrl('http://127.0.0.1:8080')).toBe(false);
    expect(isInsecureRemoteBackendUrl('http://localhost:8080')).toBe(false);
    expect(isInsecureRemoteBackendUrl('https://api.example.com')).toBe(false);
  });
});

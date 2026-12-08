import { MarketplacePluginBuilder } from '../../test/builders/MarketplacePluginBuilder';
import { ensureDefaultPlugins } from './pluginDefaults';

const mocks = vi.hoisted(() => ({
  getPlugins: vi.fn(),
  installMarketplacePlugin: vi.fn(),
  listRegistryEntries: vi.fn(),
  isAndroidRuntime: vi.fn(() => true),
  resolveActiveOnBootstrap: vi.fn(),
}));

vi.mock('../../apis/pluginMarketplaceApi', () => ({
  pluginMarketplaceApi: { getPlugins: mocks.getPlugins },
}));
vi.mock('./pluginInstall', () => ({
  installMarketplacePlugin: mocks.installMarketplacePlugin,
}));
vi.mock('./pluginRegistry', () => ({
  listRegistryEntries: mocks.listRegistryEntries,
}));
vi.mock('../providersHost', () => ({
  providersHost: { resolveActiveOnBootstrap: mocks.resolveActiveOnBootstrap },
}));
vi.mock('../../utils/runtime', () => ({
  isAndroidRuntime: mocks.isAndroidRuntime,
}));

const monochrome = new MarketplacePluginBuilder()
  .withId('nuclear-plugin-monochrome')
  .withName('Monochrome')
  .withVersion('0.2.0')
  .withDownloadUrl('https://example.com/monochrome.zip')
  .build();

const spotify = new MarketplacePluginBuilder()
  .withId('nuclear-plugin-something')
  .withName('Spotify')
  .withVersion('0.1.3')
  .withDownloadUrl('https://example.com/spotify.zip')
  .build();

const youtube = new MarketplacePluginBuilder()
  .withId('nuclear-plugin-youtube')
  .withName('YouTube')
  .withVersion('0.1.3')
  .withDownloadUrl('https://example.com/youtube.zip')
  .build();

const soundcloud = new MarketplacePluginBuilder()
  .withId('nuclear-plugin-soundcloud')
  .withName('SoundCloud')
  .withVersion('0.1.3')
  .withDownloadUrl('https://example.com/soundcloud.zip')
  .build();

const appleArtwork = new MarketplacePluginBuilder()
  .withId('nuclear-plugin-apple-artwork')
  .withName('Apple Music Artwork')
  .withVersion('1.2.0')
  .withDownloadUrl('https://example.com/apple-artwork.zip')
  .build();

const deezer = new MarketplacePluginBuilder()
  .withId('nuclear-plugin-deezer-dashboard')
  .withName('Deezer')
  .withVersion('0.1.0')
  .withDownloadUrl('https://example.com/deezer.zip')
  .build();

describe('ensureDefaultPlugins', () => {
  beforeEach(() => {
    localStorage.clear();
    mocks.getPlugins
      .mockReset()
      .mockResolvedValue([
        monochrome,
        youtube,
        soundcloud,
        spotify,
        appleArtwork,
        deezer,
      ]);
    mocks.installMarketplacePlugin.mockReset().mockResolvedValue(undefined);
    mocks.listRegistryEntries.mockReset().mockResolvedValue([]);
    mocks.isAndroidRuntime.mockReset().mockReturnValue(true);
    mocks.resolveActiveOnBootstrap.mockReset();
  });

  it('installs the streaming, metadata and dashboard defaults on an empty install', async () => {
    await ensureDefaultPlugins();

    expect(mocks.installMarketplacePlugin).toHaveBeenCalledTimes(6);
    expect(mocks.installMarketplacePlugin).toHaveBeenCalledWith(monochrome);
    expect(mocks.installMarketplacePlugin).toHaveBeenCalledWith(youtube);
    expect(mocks.installMarketplacePlugin).toHaveBeenCalledWith(soundcloud);
    expect(mocks.installMarketplacePlugin).toHaveBeenCalledWith(spotify);
    expect(mocks.installMarketplacePlugin).toHaveBeenCalledWith(appleArtwork);
    expect(mocks.installMarketplacePlugin).toHaveBeenCalledWith(deezer);
    expect(mocks.resolveActiveOnBootstrap).toHaveBeenCalled();
    expect(localStorage.getItem('nuclear.plugins.defaultsSeeded.v1')).toBe(
      '1',
    );
  });

  it('leaves an existing user plugin setup alone', async () => {
    mocks.listRegistryEntries.mockResolvedValue([{ id: 'some-user-plugin' }]);

    await ensureDefaultPlugins();

    expect(mocks.installMarketplacePlugin).not.toHaveBeenCalled();
    expect(localStorage.getItem('nuclear.plugins.defaultsSeeded.v1')).toBe(
      '1',
    );
  });

  it('does not seed again after the flag is set', async () => {
    localStorage.setItem('nuclear.plugins.defaultsSeeded.v1', '1');

    await ensureDefaultPlugins();

    expect(mocks.listRegistryEntries).not.toHaveBeenCalled();
    expect(mocks.installMarketplacePlugin).not.toHaveBeenCalled();
  });

  it('does not run outside android', async () => {
    mocks.isAndroidRuntime.mockReturnValue(false);

    await ensureDefaultPlugins();

    expect(mocks.installMarketplacePlugin).not.toHaveBeenCalled();
  });

  it('retries a partial install on the next launch', async () => {
    mocks.listRegistryEntries.mockResolvedValue([
      { id: 'nuclear-plugin-monochrome' },
      { id: 'nuclear-plugin-something' },
    ]);
    mocks.installMarketplacePlugin.mockRejectedValue(new Error('offline'));

    await ensureDefaultPlugins();

    expect(mocks.installMarketplacePlugin).toHaveBeenCalledTimes(4);
    expect(mocks.installMarketplacePlugin).toHaveBeenCalledWith(youtube);
    expect(mocks.installMarketplacePlugin).toHaveBeenCalledWith(soundcloud);
    expect(mocks.installMarketplacePlugin).toHaveBeenCalledWith(appleArtwork);
    expect(mocks.installMarketplacePlugin).toHaveBeenCalledWith(deezer);
    expect(
      localStorage.getItem('nuclear.plugins.defaultsSeeded.v1'),
    ).toBeNull();
  });
});

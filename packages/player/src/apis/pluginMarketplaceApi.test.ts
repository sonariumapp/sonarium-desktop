import { FetchMock } from '../test/mocks/fetch';
import { pluginMarketplaceApi } from './pluginMarketplaceApi';

describe('pluginMarketplaceApi', () => {
  beforeEach(() => {
    FetchMock.init();
  });

  afterEach(() => {
    FetchMock.reset();
  });

  it('reads registry-declared icons', async () => {
    FetchMock.get('sonarium-plugins', {
      version: 1,
      plugins: [
        {
          id: 'nuclear-plugin-monochrome',
          name: 'Monochrome',
          description: 'Metadata and lossless streaming from Monochrome',
          author: 'nukeop',
          repo: 'NuclearPlayer/nuclear-plugin-monochrome',
          icon: {
            type: 'link',
            link: 'https://example.com/monochrome.png',
          },
          categories: ['metadata'],
          addedAt: '2026-11-19T00:00:00Z',
        },
      ],
    });

    const [plugin] = await pluginMarketplaceApi.getPlugins();

    expect(plugin?.icon).toEqual({
      type: 'link',
      link: 'https://example.com/monochrome.png',
    });
  });

  it('accepts registry entries without an icon', async () => {
    FetchMock.get('sonarium-plugins', {
      version: 1,
      plugins: [
        {
          id: 'nuclear-plugin-test',
          name: 'Test',
          description: 'Test plugin',
          author: 'tester',
          repo: 'tester/test',
          categories: ['other'],
          addedAt: '2026-11-19T00:00:00Z',
        },
      ],
    });

    const [plugin] = await pluginMarketplaceApi.getPlugins();

    expect(plugin?.icon).toBeUndefined();
  });
});

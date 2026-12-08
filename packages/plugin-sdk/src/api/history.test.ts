import type { HistoryHost } from '../types/history';
import { HistoryAPI } from './history';

const range = { from: 1_000, to: 2_000 };

const createHost = (): HistoryHost => ({
  getEntries: vi.fn().mockResolvedValue({ items: [], total: 0 }),
  getTopArtists: vi.fn().mockResolvedValue([]),
  getTopAlbums: vi.fn().mockResolvedValue([]),
  getTopTracks: vi.fn().mockResolvedValue([]),
  getSummary: vi.fn().mockResolvedValue('summary'),
});

describe('HistoryAPI', () => {
  it('throws when no host is available', () => {
    const api = new HistoryAPI();

    expect(() => api.getEntries({ limit: 10, offset: 0 })).toThrow(
      'History host not available',
    );
  });

  it('forwards every call to the host', async () => {
    const host = createHost();
    const api = new HistoryAPI(host);

    await api.getEntries({ limit: 10, offset: 20 });
    await api.getTopArtists(range, 5);
    await api.getTopAlbums(range, 5);
    await api.getTopTracks(range, 5);
    await api.getSummary('week', 3);

    expect(host.getEntries).toHaveBeenCalledWith({ limit: 10, offset: 20 });
    expect(host.getTopArtists).toHaveBeenCalledWith(range, 5);
    expect(host.getTopAlbums).toHaveBeenCalledWith(range, 5);
    expect(host.getTopTracks).toHaveBeenCalledWith(range, 5);
    expect(host.getSummary).toHaveBeenCalledWith('week', 3);
  });
});

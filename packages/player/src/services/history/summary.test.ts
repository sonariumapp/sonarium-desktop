import type { HistoryHost } from '@nuclearplayer/plugin-sdk';

const commandMocks = vi.hoisted(() => ({
  historyHourlyListeningTime: vi.fn(),
}));

vi.mock('../tauri/bindings', () => ({ commands: commandMocks }));

const { summarize } = await import('./summary');

const now = Date.parse('2026-07-11T12:00:00Z');

const createHost = (overrides: Partial<HistoryHost> = {}): HistoryHost => ({
  getEntries: vi.fn().mockResolvedValue({ items: [], total: 0 }),
  getTopArtists: vi.fn().mockResolvedValue([]),
  getTopAlbums: vi.fn().mockResolvedValue([]),
  getTopTracks: vi.fn().mockResolvedValue([]),
  getSummary: vi.fn().mockResolvedValue('summary'),
  ...overrides,
});

describe('summarize', () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(now);
    commandMocks.historyHourlyListeningTime.mockReset();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('renders top artists, albums and tracks', async () => {
    commandMocks.historyHourlyListeningTime.mockResolvedValue({
      values: [60_000, 60_000],
    });
    const host = createHost({
      getTopArtists: vi
        .fn()
        .mockResolvedValue([
          { name: 'Artist', artworkUrl: null, msPlayed: 120_000, plays: 2 },
        ]),
      getTopAlbums: vi.fn().mockResolvedValue([
        {
          title: 'Album',
          artist: 'Artist',
          artworkUrl: null,
          msPlayed: 120_000,
          plays: 2,
        },
      ]),
      getTopTracks: vi.fn().mockResolvedValue([
        {
          title: 'Track',
          artists: ['Artist', 'Guest'],
          artworkUrl: null,
          msPlayed: 120_000,
          plays: 2,
        },
      ]),
    });

    await expect(summarize(host, 'week')).resolves.toBe(
      [
        'Last 7 days: 2m listened',
        'Top artists\n1. Artist: 2m, 2 plays',
        'Top albums\n1. Album by Artist: 2m, 2 plays',
        'Top tracks\n1. Track by Artist, Guest: 2m, 2 plays',
      ].join('\n\n'),
    );
  });

  it('uses a rolling range and the default limit', async () => {
    commandMocks.historyHourlyListeningTime.mockResolvedValue({ values: [] });
    const host = createHost();

    await summarize(host, 'month');

    expect(host.getTopArtists).toHaveBeenCalledWith(
      {
        from: Date.parse('2026-06-11T12:00:00Z'),
        to: now,
      },
      10,
    );
    expect(commandMocks.historyHourlyListeningTime).toHaveBeenCalledWith({
      from: Date.parse('2026-06-11T12:00:00Z'),
      to: now,
    });
  });

  it('returns the empty summary when there are no plays', async () => {
    commandMocks.historyHourlyListeningTime.mockResolvedValue({ values: [] });

    await expect(summarize(createHost(), 'week')).resolves.toBe(
      'Last 7 days: no plays',
    );
  });

  it('omits sections without entries', async () => {
    commandMocks.historyHourlyListeningTime.mockResolvedValue({
      values: [60_000],
    });
    const host = createHost({
      getTopTracks: vi.fn().mockResolvedValue([
        {
          title: 'Track',
          artists: [],
          artworkUrl: null,
          msPlayed: 60_000,
          plays: 1,
        },
      ]),
    });

    const summary = await summarize(host, 'week');

    expect(summary).toContain('Top tracks\n1. Track: 1m, 1 play');
    expect(summary).not.toContain('Top artists');
    expect(summary).not.toContain('Top albums');
  });
});

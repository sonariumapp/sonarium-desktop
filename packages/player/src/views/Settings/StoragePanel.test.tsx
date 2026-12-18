import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { I18nextProvider } from 'react-i18next';

import { i18n } from '@nuclearplayer/i18n';

import { StoragePanel } from './StoragePanel';

const api = vi.hoisted(() => ({
  getStorageBreakdown: vi.fn(),
  clearDisposableCaches: vi.fn(),
  toastSuccess: vi.fn(),
  toastError: vi.fn(),
}));

vi.mock('../../services/storage', () => ({
  getStorageBreakdown: api.getStorageBreakdown,
  clearDisposableCaches: api.clearDisposableCaches,
}));
vi.mock('sonner', () => ({
  toast: { success: api.toastSuccess, error: api.toastError },
}));

const breakdown = {
  cacheBytes: 1024 * 1024 * 12,
  downloadBytes: 1024 * 1024 * 100,
  localFilesBytes: null,
  historyBytes: 4096,
  pluginsBytes: 2048,
};

const mount = () =>
  render(
    <I18nextProvider i18n={i18n}>
      <StoragePanel />
    </I18nextProvider>,
  );

describe('StoragePanel', () => {
  beforeEach(() => {
    api.getStorageBreakdown.mockReset();
    api.clearDisposableCaches.mockReset();
    api.toastSuccess.mockReset();
    api.toastError.mockReset();
  });

  it('shows a loading state while storage is being measured', () => {
    api.getStorageBreakdown.mockReturnValueOnce(new Promise(() => {}));

    mount();

    expect(screen.getByText('Calculating…')).toBeInTheDocument();
  });

  it('renders disposable cache separately from user storage', async () => {
    api.getStorageBreakdown.mockResolvedValue(breakdown);

    mount();

    expect(await screen.findByText('Cache')).toBeInTheDocument();
    expect(screen.getByText('12.0 MB')).toBeInTheDocument();
    expect(screen.getByText('Your data')).toBeInTheDocument();
    expect(screen.getByText('Downloads')).toBeInTheDocument();
    expect(screen.getByText('100 MB')).toBeInTheDocument();
    expect(screen.getByText('Local files')).toBeInTheDocument();
    expect(screen.getByText('Not available')).toBeInTheDocument();
    expect(screen.getByText('History')).toBeInTheDocument();
    expect(screen.getByText('4.0 KB')).toBeInTheDocument();
    expect(screen.getByText('Plugins')).toBeInTheDocument();
    expect(screen.getByText('2.0 KB')).toBeInTheDocument();
  });

  it('shows an error state with retry', async () => {
    api.getStorageBreakdown
      .mockRejectedValueOnce(new Error('disk unavailable'))
      .mockResolvedValueOnce(breakdown);

    mount();

    expect(
      await screen.findByText('Could not read storage usage.'),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Retry' }));
    expect(await screen.findByText('Cache')).toBeInTheDocument();
  });

  it('clears disposable caches and reloads the breakdown', async () => {
    api.getStorageBreakdown
      .mockResolvedValueOnce(breakdown)
      .mockResolvedValueOnce({ ...breakdown, cacheBytes: 0 });
    api.clearDisposableCaches.mockResolvedValue(undefined);

    mount();
    expect(await screen.findByText('12.0 MB')).toBeInTheDocument();

    await userEvent.click(screen.getByRole('button', { name: 'Clear cache' }));

    await waitFor(() => {
      expect(api.clearDisposableCaches).toHaveBeenCalledTimes(1);
      expect(api.getStorageBreakdown).toHaveBeenCalledTimes(2);
    });
    expect(api.toastSuccess).toHaveBeenCalledWith('Cache cleared', {
      description:
        'The app will download artwork and provider data again when needed.',
    });
    expect(await screen.findByText('0 B')).toBeInTheDocument();
  });
});

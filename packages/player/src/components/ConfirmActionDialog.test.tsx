import { act, fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { I18nextProvider } from 'react-i18next';
import { describe, expect, it, vi } from 'vitest';

import { i18n } from '@nuclearplayer/i18n';

import { ClearQueueDialog } from './ClearQueueDialog';
import { ConfirmActionDialog } from './ConfirmActionDialog';
import { RemoveDownloadDialog } from './RemoveDownloadDialog';

const wrap = (ui: React.ReactNode) =>
  render(<I18nextProvider i18n={i18n}>{ui}</I18nextProvider>);

describe('ConfirmActionDialog', () => {
  it('runs a pending confirm only once when double-tapped', async () => {
    let resolveConfirm: (() => void) | undefined;
    const onConfirm = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          resolveConfirm = resolve;
        }),
    );
    const onClose = vi.fn();
    wrap(
      <ConfirmActionDialog
        isOpen
        title="Delete it?"
        description="This cannot be undone."
        confirmLabel="Delete"
        confirmTestId="confirm-test"
        onClose={onClose}
        onConfirm={onConfirm}
      />,
    );

    const button = screen.getByTestId('confirm-test');
    fireEvent.click(button);
    fireEvent.click(button);

    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(button).toBeDisabled();

    await act(async () => {
      resolveConfirm?.();
    });
    expect(button).not.toBeDisabled();
  });

  it('closes from the cancel button without confirming', async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    const onClose = vi.fn();
    wrap(
      <ConfirmActionDialog
        isOpen
        title="Delete it?"
        description="This cannot be undone."
        confirmLabel="Delete"
        onClose={onClose}
        onConfirm={onConfirm}
      />,
    );

    await user.click(screen.getByTestId('dialog-close'));

    expect(onConfirm).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe('destructive confirmation copy', () => {
  it('names the track and says local files stay when removing a download', () => {
    wrap(
      <RemoveDownloadDialog
        isOpen
        trackTitle="Blue Monday"
        onClose={vi.fn()}
        onConfirm={vi.fn()}
      />,
    );

    expect(screen.getByText('Remove download?')).toBeInTheDocument();
    expect(
      screen.getByText(/offline copy of "Blue Monday".*local files/i),
    ).toBeInTheDocument();
    expect(screen.getByTestId('confirm-remove-download')).toHaveTextContent(
      'Remove download',
    );
  });

  it('uses singular and plural queue counts and says downloads stay', async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    const onClose = vi.fn();
    wrap(
      <ClearQueueDialog
        isOpen
        itemCount={3}
        onClose={onClose}
        onConfirm={onConfirm}
      />,
    );

    expect(
      screen.getByText(
        /Remove all 3 tracks from the queue\? Downloads and local files are kept\./,
      ),
    ).toBeInTheDocument();
    await user.click(screen.getByTestId('confirm-clear-queue'));
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it('uses the singular queue description for one track', () => {
    wrap(
      <ClearQueueDialog
        isOpen
        itemCount={1}
        onClose={vi.fn()}
        onConfirm={vi.fn()}
      />,
    );

    expect(
      screen.getByText(
        /Remove 1 track from the queue\? Downloads and local files are kept\./,
      ),
    ).toBeInTheDocument();
  });
});

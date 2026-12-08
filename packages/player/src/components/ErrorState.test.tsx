import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { I18nextProvider } from 'react-i18next';

import { i18n } from '@nuclearplayer/i18n';

import { ErrorState } from './ErrorState';

const renderErrorState = (ui: React.ReactElement) =>
  render(<I18nextProvider i18n={i18n}>{ui}</I18nextProvider>);

describe('ErrorState', () => {
  it('shows the message and retries on demand', async () => {
    const onRetry = vi.fn();
    renderErrorState(
      <ErrorState message="Could not load this album" onRetry={onRetry} />,
    );

    expect(screen.getByText('Could not load this album')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Retry' }));

    expect(onRetry).toHaveBeenCalledTimes(1);
  });

  it('omits the retry action when no handler is given', () => {
    renderErrorState(<ErrorState message="Could not load this album" />);

    expect(screen.queryByRole('button')).not.toBeInTheDocument();
  });
});

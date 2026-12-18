import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { I18nextProvider } from 'react-i18next';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { i18n } from '@nuclearplayer/i18n';

import {
  getDiagnosticsState,
  recordDiagnosticFailure,
  resetDiagnosticsForTesting,
} from '../../services/diagnostics';
import { LocalDiagnosticsPanel } from './LocalDiagnosticsPanel';

const mount = (onShare = vi.fn()) =>
  render(
    <I18nextProvider i18n={i18n}>
      <LocalDiagnosticsPanel onShare={onShare} />
    </I18nextProvider>,
  );

describe('LocalDiagnosticsPanel', () => {
  beforeEach(() => {
    resetDiagnosticsForTesting();
  });

  afterEach(() => {
    resetDiagnosticsForTesting();
  });

  it('explains that diagnostics stay local and calls share', async () => {
    const onShare = vi.fn();
    mount(onShare);

    expect(screen.getByText(/Kept on this device only/)).toBeInTheDocument();
    await userEvent.click(
      screen.getByRole('button', { name: 'Share redacted logs' }),
    );
    expect(onShare).toHaveBeenCalledTimes(1);
  });

  it('lists recent failures and clears them', async () => {
    recordDiagnosticFailure({
      kind: 'playback',
      code: 'media-error',
      message: 'failed https://stream.test/a?token=secret',
    });

    mount();

    expect(screen.getByText('media-error')).toBeInTheDocument();
    expect(
      screen.getByText('failed https://stream.test/a?[REDACTED]'),
    ).toBeInTheDocument();
    expect(screen.queryByText(/token=secret/)).not.toBeInTheDocument();

    await userEvent.click(
      screen.getByRole('button', { name: 'Clear failures' }),
    );
    expect(getDiagnosticsState().failures).toEqual([]);
  });
});

import { screen } from '@testing-library/react';

import { registerBuiltInCoreSettings } from '../../services/coreSettings';
import { resetInMemoryTauriStore } from '../../test/utils/inMemoryTauriStore';
import { SettingsWrapper } from './Settings.test-wrapper';

vi.mock('@tauri-apps/api/core', async () => {
  const { defaultInvokeResult } =
    await import('../../test/utils/defaultInvokeResult');
  return {
    invoke: vi.fn((cmd: string) => defaultInvokeResult(cmd)),
  };
});

describe('Settings view', async () => {
  beforeEach(() => {
    resetInMemoryTauriStore();
    registerBuiltInCoreSettings();
  });
  it('(Snapshot) renders the settings view', async () => {
    const { getByRole } = await SettingsWrapper.mount();
    await screen.findByText('Your data');
    expect(getByRole('dialog')).toMatchSnapshot();
  });
});

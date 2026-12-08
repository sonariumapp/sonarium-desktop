import { render, screen } from '@testing-library/react';
import { BlocksIcon, PaletteIcon } from 'lucide-react';

import { SettingsNavigationSection, SettingsPanel } from './SettingsPanel';

const sections: SettingsNavigationSection[] = [
  {
    id: 'general',
    label: 'Settings',
    items: [
      { id: 'appearance', label: 'Appearance' },
      { id: 'general', label: 'General' },
    ],
    activeItemId: 'appearance',
    onSelect: () => {},
  },
  {
    id: 'app',
    label: 'App',
    items: [
      { id: 'app-plugins', label: 'Plugins', icon: <BlocksIcon /> },
      { id: 'themes', label: 'Themes', icon: <PaletteIcon /> },
    ],
    activeItemId: null,
    onSelect: () => {},
  },
];

describe('SettingsPanel', () => {
  it('(Snapshot) renders when open', () => {
    render(
      <SettingsPanel isOpen onClose={() => {}} sections={sections}>
        <div>General content</div>
      </SettingsPanel>,
    );
    expect(screen.getByRole('dialog')).toMatchSnapshot();
  });

  it('renders the settings header with the close control', () => {
    render(
      <SettingsPanel isOpen onClose={() => {}} sections={sections}>
        <div>General content</div>
      </SettingsPanel>,
    );
    expect(screen.getByTestId('settings-panel-header')).toHaveTextContent(
      'Settings',
    );
    expect(screen.getByRole('button', { name: 'Close' })).toBeInTheDocument();
  });

  it('marks the active category and app tab for assistive tech', () => {
    render(
      <SettingsPanel
        isOpen
        onClose={() => {}}
        sections={sections.map((section) =>
          section.id === 'app'
            ? { ...section, activeItemId: 'app-plugins' }
            : section,
        )}
      >
        <div>General content</div>
      </SettingsPanel>,
    );
    expect(
      screen.getByTestId('settings-navigation-item-appearance'),
    ).toHaveAttribute('aria-current', 'true');
    expect(
      screen.getByTestId('settings-navigation-item-app-plugins'),
    ).toHaveAttribute('aria-current', 'page');
    expect(
      screen.getByTestId('settings-navigation-item-themes'),
    ).not.toHaveAttribute('aria-current');
  });
});

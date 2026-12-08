import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { Music } from 'lucide-react';

import { PluginItem } from './PluginItem';

describe('PluginItem', () => {
  it('(Snapshot) renders with all props', () => {
    const { asFragment } = render(
      <PluginItem
        className="border-accent-red"
        name="YouTube Music"
        author="Nuclear Team"
        description="Stream music directly from YouTube Music with full search and playlist support."
        version="1.2.3"
        icon={<Music size={24} />}
        onViewDetails={() => {}}
        loadTimeMs={200}
        warning
        warningText="Loaded with errors"
      />,
    );

    expect(asFragment()).toMatchSnapshot();
  });

  it('(Snapshot) renders disabled state', () => {
    const { asFragment } = render(
      <PluginItem
        name="Disabled Plugin"
        author="Nuclear Team"
        description="This plugin is currently disabled."
        icon={<Music size={24} />}
        disabled
      />,
    );

    expect(asFragment()).toMatchSnapshot();
  });

  it('(Snapshot) renders rightAccessory content', () => {
    const { asFragment } = render(
      <PluginItem
        name="Accessory Plugin"
        author="Nuclear Team"
        description="Has accessory on the right."
        rightAccessory={<span>Accessory</span>}
      />,
    );

    expect(asFragment()).toMatchSnapshot();
  });

  it('displays the version inline with the author', () => {
    const { getByTestId } = render(
      <PluginItem
        name="YouTube Music"
        author="Nuclear Team"
        description="Stream music from YouTube."
        version="1.2.3"
      />,
    );

    expect(getByTestId('plugin-version')).toHaveTextContent('v1.2.3');
    expect(getByTestId('plugin-version').parentElement).toContainElement(
      getByTestId('plugin-author'),
    );
  });

  it('shows the off badge without dimming the card when disabled', () => {
    const { getByTestId } = render(
      <PluginItem
        name="YouTube Music"
        author="Nuclear Team"
        description="Stream music from YouTube."
        disabled
      />,
    );

    expect(getByTestId('plugin-disabled-badge')).toHaveTextContent('OFF');
    expect(getByTestId('plugin-item')).not.toHaveClass('opacity-30');
  });

  it('displays an update available indicator', () => {
    const { getByTestId } = render(
      <PluginItem
        name="YouTube Music"
        author="Nuclear Team"
        description="Stream music from YouTube."
        version="1.2.3"
        updateAvailable
      />,
    );

    expect(getByTestId('plugin-update-available')).toHaveTextContent(
      'Update available',
    );
  });

  it.each([
    {
      title: 'reloads the plugin when reload button is clicked',
      triggerProp: 'onReload' as const,
      testId: 'plugin-action-reload',
    },
    {
      title: 'removes the plugin when remove button is clicked',
      triggerProp: 'onRemove' as const,
      testId: 'plugin-action-remove',
    },
  ])('$title', async ({ triggerProp, testId }) => {
    const handler = vi.fn();

    const { getByTestId } = render(
      <PluginItem
        name="YouTube Music"
        author="Nuclear Team"
        description="Stream music directly from YouTube Music with full search and playlist support."
        {...{ [triggerProp]: handler }}
      />,
    );

    await userEvent.click(getByTestId('plugin-actions-menu'));
    const actionButton = await screen.findByTestId(testId);
    await userEvent.click(actionButton);

    expect(handler).toHaveBeenCalled();
  });

  it('keeps actions behind the overflow menu and marks remove as danger', async () => {
    render(
      <PluginItem
        name="YouTube Music"
        author="Nuclear Team"
        description="Stream music from YouTube."
        onReload={vi.fn()}
        onRemove={vi.fn()}
      />,
    );

    expect(
      screen.queryByTestId('plugin-action-reload'),
    ).not.toBeInTheDocument();

    await userEvent.click(screen.getByTestId('plugin-actions-menu'));

    expect(await screen.findByTestId('plugin-action-remove')).toHaveClass(
      'text-accent-red',
    );
  });
});

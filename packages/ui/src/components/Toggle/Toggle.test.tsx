import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import { Toggle } from './Toggle';

const knob = (container: HTMLElement) =>
  container.querySelector('[data-testid="toggle-knob"]');

const renderToggle = (checked: boolean, onChange = vi.fn()) => {
  const result = render(
    <Toggle
      checked={checked}
      onChange={onChange}
      aria-label="Test toggle"
      data-testid="toggle"
    />,
  );
  return { ...result, onChange };
};

describe('Toggle', () => {
  it('moves the knob with the checked state', () => {
    const off = renderToggle(false);
    expect(knob(off.container)).toHaveClass('translate-x-1');
    expect(knob(off.container)).not.toHaveClass('translate-x-5');
    off.unmount();

    const on = renderToggle(true);
    expect(knob(on.container)).toHaveClass('translate-x-5');
    expect(knob(on.container)).not.toHaveClass('translate-x-1');
  });

  it('reports the next state on click', async () => {
    const { onChange } = renderToggle(false);
    await userEvent.click(screen.getByTestId('toggle'));
    expect(onChange).toHaveBeenCalledWith(true);
  });
});

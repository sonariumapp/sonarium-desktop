import { useHotkeys } from 'react-hotkeys-hook';

import { useShortcutsStore } from '../stores/shortcutsStore';
import { COMMANDS } from './commands';

const INTERACTIVE_FOCUS_SELECTOR = [
  'a[href]',
  'button',
  'input',
  'select',
  'textarea',
  'summary',
  '[role="button"]',
  '[role="tab"]',
  '[role="menuitem"]',
  '[contenteditable="true"]',
].join(', ');

export const useShortcut = (commandId: string, handler: () => void): void => {
  const override = useShortcutsStore((state) => state.overrides[commandId]);
  const isRecording = useShortcutsStore((state) => state.isRecording);
  const binding = override ?? COMMANDS[commandId]?.defaultShortcut ?? '';

  useHotkeys(
    binding,
    (event) => {
      // A focused control owns its Space/Enter, so the global shortcut must
      // not swallow the key or prevent the control's own activation.
      const active = document.activeElement;
      if (
        active instanceof HTMLElement &&
        active.closest(INTERACTIVE_FOCUS_SELECTOR)
      ) {
        return;
      }
      event.preventDefault();
      handler();
    },
    {
      enableOnFormTags: false,
      preventDefault: false,
      delimiter: '|',
      enabled: !isRecording,
    },
  );
};

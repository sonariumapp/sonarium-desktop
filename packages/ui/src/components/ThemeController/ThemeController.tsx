import { Monitor, Moon, Sun } from 'lucide-react';
import { FC, useEffect } from 'react';

import { Button } from '../Button';

export type ThemeMode = 'system' | 'light' | 'dark';

type ThemeControllerProps = {
  mode?: ThemeMode;
  onModeChange?: (mode: ThemeMode) => void;
  isDark?: boolean;
  onThemeChange?: (isDark: boolean) => void;
  onPointerDown?: () => void;
  disabled?: boolean;
  className?: string;
};

const applyDark = (dark: boolean) => {
  if (dark) {
    document.documentElement.setAttribute('data-theme', 'dark');
  } else {
    document.documentElement.removeAttribute('data-theme');
  }
};

const nextMode = (mode: ThemeMode, effectiveDark: boolean): ThemeMode => {
  // From system, go to the opposite of the current OS theme so the first
  // tap always produces a visible change. Then toggle explicit light/dark
  // and return to system on the third tap.
  if (mode === 'system') {
    return effectiveDark ? 'light' : 'dark';
  }
  if (mode === 'light') {
    return 'dark';
  }
  return 'system';
};

export const ThemeController: FC<ThemeControllerProps> = ({
  mode,
  onModeChange,
  isDark,
  onThemeChange,
  onPointerDown,
  disabled,
  className,
}) => {
  const resolvedMode: ThemeMode = mode ?? (isDark ? 'dark' : 'light');

  const handleChange = () => {
    if (mode && onModeChange) {
      const next = nextMode(mode, isDark ?? resolvedMode === 'dark');
      if (next === 'light') {
        applyDark(false);
      } else if (next === 'dark') {
        applyDark(true);
      } else if (typeof window !== 'undefined' && window.matchMedia) {
        applyDark(window.matchMedia('(prefers-color-scheme: dark)').matches);
      }
      onModeChange(next);
      return;
    }

    const nextIsDark = !isDark;
    applyDark(nextIsDark);
    onThemeChange?.(nextIsDark);
  };

  useEffect(() => {
    if (isDark !== undefined) {
      applyDark(isDark);
    }
  }, [isDark]);

  const Icon =
    resolvedMode === 'system' ? Monitor : resolvedMode === 'dark' ? Moon : Sun;

  return (
    <Button
      type="button"
      variant="text"
      size="icon"
      onPointerDown={onPointerDown}
      onClick={(e) => {
        e.stopPropagation();
        handleChange();
      }}
      disabled={disabled}
      aria-label={`Theme: ${resolvedMode}`}
      aria-pressed={resolvedMode !== 'system'}
      className={className}
    >
      <Icon size={18} />
    </Button>
  );
};

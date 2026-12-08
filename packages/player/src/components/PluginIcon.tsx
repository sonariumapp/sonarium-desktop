import { Puzzle } from 'lucide-react';
import { useState } from 'react';

import { PluginIcon } from '@nuclearplayer/plugin-sdk';

interface PluginIconComponentProps {
  icon: PluginIcon | undefined;
  name: string;
}

const getMonogram = (name: string) => {
  const words = name
    .trim()
    .split(/[\s._-]+/)
    .filter(Boolean);
  if (words.length === 0) {
    return '';
  }
  if (words.length === 1) {
    return words[0].slice(0, 2).toUpperCase();
  }
  return `${words[0][0]}${words[1][0]}`.toUpperCase();
};

export const PluginIconComponent = ({
  icon,
  name,
}: PluginIconComponentProps) => {
  const [failed, setFailed] = useState(false);
  const monogram = getMonogram(name);

  if (
    icon &&
    typeof icon === 'object' &&
    icon.type === 'link' &&
    typeof icon.link === 'string' &&
    !failed
  ) {
    return (
      <img
        src={icon.link}
        alt={`${name} icon`}
        className="h-full w-full object-contain"
        draggable={false}
        loading="lazy"
        decoding="async"
        onError={() => setFailed(true)}
      />
    );
  }

  if (monogram) {
    return (
      <span
        data-testid="plugin-icon-monogram"
        aria-hidden="true"
        className="font-heading text-foreground text-lg leading-none font-extrabold tracking-tight select-none"
      >
        {monogram}
      </span>
    );
  }

  return (
    <Puzzle
      data-testid="plugin-icon-fallback"
      size={24}
      className="opacity-45"
    />
  );
};

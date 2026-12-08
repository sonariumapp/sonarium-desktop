import { useEffect, useState } from 'react';

import {
  resetLyricsOffsetMs,
  setLyricsOffsetMs,
} from '../services/lyricsOffset';

const OFFSET_STEP_MS = 100;

export const useLyricsOffset = () => {
  const [offsetMs, setOffsetMs] = useState(0);

  useEffect(() => {
    setLyricsOffsetMs(offsetMs);
  }, [offsetMs]);

  useEffect(() => () => resetLyricsOffsetMs(), []);

  return {
    offsetMs,
    showEarlier: () => setOffsetMs((current) => current - OFFSET_STEP_MS),
    showLater: () => setOffsetMs((current) => current + OFFSET_STEP_MS),
  };
};

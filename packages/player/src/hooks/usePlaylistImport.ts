import { open } from '@tauri-apps/plugin-dialog';
import { readTextFile } from '@tauri-apps/plugin-fs';
import { useCallback } from 'react';
import { toast } from 'sonner';

import { useTranslation } from '@nuclearplayer/i18n';

import { importPlaylistFromJson } from '../services/playlistImport';
import { parseM3u8 } from '../services/playlistM3u';
import { usePlaylistStore } from '../stores/playlistStore';
import { reportError } from '../utils/logging';

export const usePlaylistImport = () => {
  const { t } = useTranslation('playlists');

  const importFromJson = useCallback(async () => {
    try {
      const filePath = await open({
        filters: [{ name: 'JSON', extensions: ['json'] }],
      });

      if (!filePath) {
        return;
      }

      const content = await readTextFile(filePath as string);
      const parsed = JSON.parse(content);
      const playlists = importPlaylistFromJson(parsed);

      if (playlists.length === 0) {
        toast.warning(t('importNoPlaylists'));
        return;
      }

      const store = usePlaylistStore.getState();
      for (const playlist of playlists) {
        await store.importPlaylist(playlist);
      }
      toast.success(
        playlists.length === 1
          ? t('importSuccess')
          : t('importBatchSuccess', { count: playlists.length }),
      );
    } catch (error) {
      await reportError('playlists', {
        userMessage: t('importError'),
        error,
      });
    }
  }, [t]);

  const importFromM3u8 = useCallback(async () => {
    try {
      const filePath = await open({
        filters: [{ name: 'M3U / M3U8', extensions: ['m3u', 'm3u8'] }],
      });

      if (!filePath) {
        return;
      }

      const content = await readTextFile(filePath as string);
      const name =
        (filePath as string)
          .split(/[\\/]/)
          .pop()
          ?.replace(/\.(m3u8?|M3U8?)$/, '') || 'Imported playlist';
      const playlist = parseM3u8(content, name);

      if (playlist.items.length === 0) {
        toast.warning(t('importNoPlaylists'));
        return;
      }

      await usePlaylistStore.getState().importPlaylist(playlist);
      toast.success(t('importSuccess'));
    } catch (error) {
      await reportError('playlists', {
        userMessage: t('importError'),
        error,
      });
    }
  }, [t]);

  return { importFromJson, importFromM3u8 };
};

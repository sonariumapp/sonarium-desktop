/**
 * Default Tauri `invoke` results used by tests that mock `@tauri-apps/api/core`
 * with a blanket implementation and only override individual commands via
 * `commandMocks` (or focused mocks) when they matter.
 *
 * The defaults must match the shapes returned by the generated command bindings
 * in `services/tauri/bindings.ts` so unmocked calls resolve to usable values
 * instead of garbage (e.g. iterating over a number crashes React components).
 */
export const defaultInvokeResult = async (cmd: string): Promise<unknown> => {
  switch (cmd) {
    case 'stream_server_port':
      // Any non-privileged local port works for tests.
      return 9100;
    case 'is_flatpak':
      return false;
    case 'ytdlp_ensure_installed':
      return true;
    case 'history_first_play_at':
      return null;
    case 'history_take_recovery_notice':
      return null;
    case 'history_fetch':
      return { items: [], total: 0 };
    case 'history_hourly_listening_time':
      return { values: [] };
    case 'history_daily_listening_time':
      return [];
    case 'get_startup_logs':
      return [];
    default:
      if (cmd.startsWith('history_top')) {
        // Top tracks/artists/albums lists.
        return [];
      }
      if (
        [
          'download_file',
          'copy_dir_recursive',
          'extract_zip',
          'http_api_stop',
          'mpd_stop',
          'discord_disconnect',
          'discord_clear_activity',
          'bridge_respond',
          'bridge_notify',
          'history_record_event',
          'history_delete_range',
          'discord_connect',
          'discord_set_activity',
        ].includes(cmd)
      ) {
        return null;
      }
      // Generic fallbacks for collection-shaped commands.
      return [];
  }
};

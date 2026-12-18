import { invoke } from '@tauri-apps/api/core';

export const isFlatpak = async (): Promise<boolean> => {
  return invoke<boolean>('is_flatpak');
};

export const copyDirRecursive = async (
  from: string,
  to: string,
): Promise<void> => {
  await invoke('copy_dir_recursive', { from, to });
};

export const extractZip = async (
  zipPath: string,
  destPath: string,
): Promise<void> => {
  await invoke('extract_zip', { zipPath, destPath });
};

export const downloadFile = async (
  url: string,
  destPath: string,
  downloadId?: string,
): Promise<void> => {
  await invoke('download_file', { url, destPath, downloadId });
};

export const cancelDownload = async (downloadId: string): Promise<boolean> => {
  return invoke<boolean>('cancel_download', { downloadId });
};

export const getFreeSpace = async (): Promise<number | null> => {
  try {
    const value = await invoke<number | null>('free_space');
    if (typeof value === 'number' && Number.isFinite(value) && value >= 0) {
      return value;
    }
    return null;
  } catch {
    return null;
  }
};

export const sha256File = async (path: string): Promise<string> => {
  return invoke<string>('sha256_file', { path });
};

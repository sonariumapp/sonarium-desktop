import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type { LogEntryData } from '@nuclearplayer/ui';

import {
  recordDiagnosticFailure,
  resetDiagnosticsForTesting,
} from '../services/diagnostics';
import { generateExportContent } from './useLogExport';

vi.mock('@tauri-apps/api/app', () => ({
  getVersion: vi.fn().mockResolvedValue('1.0.0-beta.1'),
}));

const createLog = (message: string): LogEntryData => ({
  id: 'log-1',
  timestamp: new Date('2026-12-18T10:00:00.000Z'),
  level: 'error',
  target: 'webview',
  source: { type: 'core', scope: 'playback' },
  message,
});

describe('generateExportContent', () => {
  beforeEach(() => {
    resetDiagnosticsForTesting();
  });

  afterEach(() => {
    resetDiagnosticsForTesting();
  });

  it('redacts URLs, query tokens and auth headers in log lines', async () => {
    const content = await generateExportContent([
      createLog(
        'Set source: https://cdn.example.com/a.flac?token=secret-token&sig=abc Authorization: Bearer bearer-secret',
      ),
      createLog('Failed https://user:pass@example.com/stream?api_key=key123'),
    ]);

    expect(content).toContain('# Sonarium - Redacted Log Export');
    expect(content).toContain('https://cdn.example.com/a.flac?[REDACTED]');
    expect(content).toContain('https://example.com/stream?[REDACTED]');
    expect(content).not.toContain('secret-token');
    expect(content).not.toContain('bearer-secret');
    expect(content).not.toContain('user:pass');
    expect(content).not.toContain('key123');
  });

  it('includes redacted local diagnostics in the export', async () => {
    recordDiagnosticFailure({
      kind: 'playback',
      code: 'ERROR_CODE_IO_BAD_HTTP_STATUS',
      message: 'failed https://stream.test/track?token=failure-secret',
    });

    const content = await generateExportContent([]);

    expect(content).toContain('# Recent playback and stream failures:');
    expect(content).toContain(
      'playback ERROR_CODE_IO_BAD_HTTP_STATUS: failed https://stream.test/track?[REDACTED]',
    );
    expect(content).not.toContain('failure-secret');
  });
});

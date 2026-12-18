import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import {
  clearDiagnosticFailures,
  formatDiagnosticsForExport,
  getDiagnosticsState,
  recordDiagnosticFailure,
  resetDiagnosticsForTesting,
} from './diagnostics';

describe('diagnostics', () => {
  beforeEach(() => {
    resetDiagnosticsForTesting();
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-18T10:00:00Z'));
  });

  afterEach(() => {
    resetDiagnosticsForTesting();
    vi.useRealTimers();
  });

  it('stores only redacted failures and keeps the newest five', () => {
    for (let i = 0; i < 6; i++) {
      recordDiagnosticFailure({
        kind: 'playback',
        code: `ERROR_${i}`,
        message: `failed https://cdn.test/${i}?token=secret-${i}`,
      });
    }
    const failures = getDiagnosticsState().failures;
    expect(failures).toHaveLength(5);
    expect(failures[0]?.code).toBe('ERROR_5');
    expect(failures[0]?.message).toBe('failed https://cdn.test/5?[REDACTED]');
    expect(JSON.stringify(failures)).not.toContain('secret-');

    clearDiagnosticFailures();
    expect(getDiagnosticsState().failures).toEqual([]);
  });

  it('supports stream and service failure kinds with readable defaults', () => {
    const stream = recordDiagnosticFailure({
      kind: 'stream',
      message: 'No candidates https://stream.test/a?token=secret',
    });
    const service = recordDiagnosticFailure({ kind: 'service' });

    expect(stream.code).toBe('stream-failed');
    expect(stream.message).toBe(
      'No candidates https://stream.test/a?[REDACTED]',
    );
    expect(service.code).toBe('service-failed');
    expect(getDiagnosticsState().failures).toHaveLength(2);
  });

  it('formats diagnostics for export without secrets', () => {
    recordDiagnosticFailure({
      kind: 'stream',
      code: 'stream-failed',
      message: 'failed https://x.test/start?token=failure-secret',
    });

    const lines = formatDiagnosticsForExport().join('\n');
    expect(lines).toContain('# Recent playback and stream failures:');
    expect(lines).toContain('[2026-12-18T10:00:00.000Z] stream stream-failed');
    expect(lines).toContain('https://x.test/start?[REDACTED]');
    expect(lines).not.toContain('failure-secret');
  });

  it('formats no lines when there are no failures', () => {
    expect(formatDiagnosticsForExport()).toEqual([]);
  });
});

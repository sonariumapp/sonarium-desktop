import { describe, expect, it } from 'vitest';

import { redactSensitiveText, redactUrl } from './privacyRedaction';

describe('privacyRedaction', () => {
  it('redacts credentials, query strings and fragments from URLs', () => {
    expect(
      redactUrl(
        'https://user:pass@example.com/stream/1?token=secret&expires=123#frag',
      ),
    ).toBe('https://example.com/stream/1?[REDACTED]#[REDACTED]');
    expect(redactUrl('wss://example.com/socket?api_key=secret')).toBe(
      'wss://example.com/socket?[REDACTED]',
    );
    expect(redactUrl('https://example.com/library/track')).toBe(
      'https://example.com/library/track',
    );
  });

  it('redacts URLs inside log text and keeps trailing punctuation', () => {
    const output = redactSensitiveText(
      'GET https://cdn.example.com/a.mp3?token=secret&sig=abc, failed',
    );
    expect(output).toBe('GET https://cdn.example.com/a.mp3?[REDACTED], failed');
    expect(output).not.toContain('secret');
    expect(output).not.toContain('sig=abc');
  });

  it('redacts headers, bearer tokens and sensitive key/value pairs', () => {
    const authorization = redactSensitiveText(
      'Authorization: Bearer abcdef123456789',
    );
    expect(authorization).toBe('Authorization: [REDACTED]');
    expect(authorization).not.toContain('abcdef123456789');

    expect(redactSensitiveText('Bearer abcdef123456789')).toBe(
      'Bearer [REDACTED]',
    );
    expect(redactSensitiveText('token=topsecret')).toBe('token=[REDACTED]');
    expect(redactSensitiveText('{"api_key":"key123"}')).toBe(
      '{api_key:[REDACTED]}',
    );
    expect(redactSensitiveText('password: hunter2')).toBe(
      'password:[REDACTED]',
    );
  });

  it('leaves harmless log messages intact', () => {
    expect(
      redactSensitiveText('Native playback failure: network timeout'),
    ).toBe('Native playback failure: network timeout');
    expect(redactSensitiveText('Track loaded from /music/a.flac')).toBe(
      'Track loaded from /music/a.flac',
    );
  });
});

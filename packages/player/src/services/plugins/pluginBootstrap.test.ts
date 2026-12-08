import { withTimeout } from './pluginBootstrap';

describe('withTimeout', () => {
  it('resolves a fast task', async () => {
    await expect(
      withTimeout(Promise.resolve('ok'), 'plugin', 50),
    ).resolves.toBe('ok');
  });

  it('rejects a hanging task so one plugin cannot block startup', async () => {
    await expect(
      withTimeout(new Promise(() => {}), 'plugin broken', 5),
    ).rejects.toThrow('plugin broken timed out');
  });

  it('clears the timeout after a fast task', async () => {
    vi.useFakeTimers();
    await withTimeout(Promise.resolve('ok'), 'plugin', 1000);
    expect(vi.getTimerCount()).toBe(0);
    vi.useRealTimers();
  });
});

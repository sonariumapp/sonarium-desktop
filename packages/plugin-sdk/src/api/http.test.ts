import { HttpAPI } from './http';

describe('HttpAPI', () => {
  it.each([204, 205, 304])(
    'delivers null-body HTTP %i responses without throwing',
    async (status) => {
      const api = new HttpAPI({
        fetch: async () => ({
          status,
          headers: { 'x-test': '1' },
          body: 'ignored',
        }),
      });

      const response = await api.fetch('https://example.com/delete');
      expect(response.status).toBe(status);
      expect(await response.text()).toBe('');
    },
  );

  it('delivers normal bodies untouched', async () => {
    const api = new HttpAPI({
      fetch: async () => ({
        status: 200,
        headers: { 'content-type': 'application/json' },
        body: '{"ok":true}',
      }),
    });

    const response = await api.fetch('https://example.com/data');
    expect(response.status).toBe(200);
    await expect(response.json()).resolves.toEqual({ ok: true });
  });
});

import { test, expect, APP_ROOT_SELECTOR } from './fixtures/app';

test.describe('harness bootstrap', () => {
  test('health endpoint responds 200 from the managed Axum server', async ({ request }) => {
    const response = await request.get('/api/v1/health');
    expect(response.status()).toBe(200);
  });

  test('desktop browser mounts the Leptos WASM app', async ({ appPage }) => {
    await expect(appPage.locator(APP_ROOT_SELECTOR)).toHaveCount(1);
  });
});

import { test as base, expect, type Page } from '@playwright/test';

export const APP_ROOT_SELECTOR = '.midnight-app';

/** Page fixture that navigates to the root and waits for the Leptos WASM app to mount. */
export const test = base.extend<{ appPage: Page }>({
  appPage: async ({ page }, use) => {
    await page.goto('/');
    await expect(page.locator(APP_ROOT_SELECTOR)).toBeVisible();
    await use(page);
  },
});

export { expect };

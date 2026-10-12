import { test as base, expect, type Page } from '@playwright/test';

// Spec names '.midnight-app', but the shipped App component (crates/frontend/src/components/mod.rs) renders '.app-shell' as its root.
export const APP_ROOT_SELECTOR = '.app-shell';

/** Page fixture that navigates to the root and waits for the Leptos WASM app to mount. */
export const test = base.extend<{ appPage: Page }>({
  appPage: async ({ page }, use) => {
    await page.goto('/');
    await expect(page.locator(APP_ROOT_SELECTOR)).toBeVisible();
    await use(page);
  },
});

export { expect };

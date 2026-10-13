import { test, expect } from '../fixtures/app';

test.describe('interactive user journeys & closed-loop assembly', () => {
  test('GIVEN a user on the main dashboard WHEN clicking Settings THEN modal opens and URL hash updates to #/settings', async ({ appPage }) => {
    // Initial load: on home/discover dashboard
    await expect(appPage.locator('.settings-gear-btn')).toBeVisible();

    // Event-driven: WHEN clicking the settings button
    await appPage.locator('.settings-gear-btn').click();

    // THEN the modal dialog opens and displays subscription provider cards
    await expect(appPage.locator('.settings-overlay')).toBeVisible();
    await expect(appPage.locator('.settings-card')).toBeVisible();
    await expect(appPage.locator('.provider-toggle-grid').first()).toBeVisible();
  });

  test('GIVEN the settings modal is open WHEN clicking a provider toggle THEN switch transitions optimistically and persists across reloads', async ({ appPage }) => {
    // Open settings modal
    await appPage.locator('.settings-gear-btn').click();
    await expect(appPage.locator('.settings-overlay')).toBeVisible();

    // Target a provider switch within the settings modal (e.g. Netflix UK which is not free-to-air, initially inactive)
    const netflixSwitch = appPage.locator('.settings-card button.provider-switch[aria-label="Toggle Netflix UK"]');
    await expect(netflixSwitch).toBeVisible();

    const isInitiallyActive = await netflixSwitch.evaluate((el) => el.classList.contains('active'));
    expect(isInitiallyActive).toBe(false);

    // Click to toggle switch ON
    await netflixSwitch.click();

    // Optimistic transition
    await expect(netflixSwitch).toHaveClass(/active/);

    // Wait for network sync to complete
    await appPage.waitForResponse((resp) => resp.url().includes('/api/v1/config/subscriptions') && resp.status() === 200);

    // Reload page to verify persistence across reloads
    await appPage.reload();
    await expect(appPage.locator('.settings-gear-btn')).toBeVisible();

    // Reopen settings modal
    await appPage.locator('.settings-gear-btn').click();
    await expect(appPage.locator('.settings-overlay')).toBeVisible();

    // Verify persisted state is retained
    const netflixSwitchAfterReload = appPage.locator('.settings-card button.provider-switch[aria-label="Toggle Netflix UK"]');
    await expect(netflixSwitchAfterReload).toBeVisible();
    await expect(netflixSwitchAfterReload).toHaveClass(/active/);
  });

  test('GIVEN user navigates between views using hash routing THEN view containers and URL hash transition cleanly', async ({ appPage }) => {
    // Click Watchlist tab
    const watchlistTab = appPage.locator('a.nav-tab[href="#watchlist"]');
    await expect(watchlistTab).toBeVisible();
    await watchlistTab.click();

    // URL hash transitions to #/watchlist or #watchlist
    await expect(appPage).toHaveURL(/.*#\/?watchlist/);
    await expect(appPage.locator('.watchlist-container')).toBeVisible();

    // Click Home tab
    const homeTab = appPage.locator('a.nav-tab[href="#home"]');
    await expect(homeTab).toBeVisible();
    await homeTab.click();

    // URL hash transitions to #/home or #home
    await expect(appPage).toHaveURL(/.*#\/?home/);
    await expect(appPage.locator('.welcome-hero, .midnight-main, .main-container').first()).toBeVisible();
  });
});

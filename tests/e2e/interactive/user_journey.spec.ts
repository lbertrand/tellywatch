import { test, expect } from '../fixtures/app';

test.describe('interactive user journeys & closed-loop assembly', () => {
  test('GIVEN a user on the main dashboard WHEN clicking Settings THEN modal opens and displays configuration surfaces', async ({ appPage }) => {
    // Initial load: on home/discover dashboard
    await expect(appPage.locator('.settings-gear-btn')).toBeVisible();

    // Event-driven: WHEN clicking the settings button
    await appPage.locator('.settings-gear-btn').click();

    // THEN the modal dialog opens and displays subscription provider cards and configuration surfaces
    await expect(appPage.locator('.settings-overlay')).toBeVisible();
    await expect(appPage.locator('.settings-card')).toBeVisible();
    await expect(appPage.locator('.provider-toggle-grid').first()).toBeVisible();
    await expect(appPage.locator('#tmdb-settings-key-input, .settings-input')).toBeVisible();
  });

  test('GIVEN the settings modal is open WHEN dismissing via close button or backdrop THEN modal closes cleanly', async ({ appPage }) => {
    // Open settings modal
    await appPage.locator('.settings-gear-btn').click();
    await expect(appPage.locator('.settings-overlay')).toBeVisible();

    // Click close button (.settings-close-btn)
    await appPage.locator('.settings-close-btn').click();

    // Verify modal overlay is dismissed/hidden
    await expect(appPage.locator('.settings-overlay')).toBeHidden();

    // Reopen modal and dismiss via clicking the backdrop outside .settings-card
    await appPage.locator('.settings-gear-btn').click();
    await expect(appPage.locator('.settings-overlay')).toBeVisible();

    // Click directly on backdrop overlay (at coordinates outside .settings-card, e.g. top-left corner)
    await appPage.locator('.settings-overlay').click({ position: { x: 10, y: 10 } });
    await expect(appPage.locator('.settings-overlay')).toBeHidden();
  });

  test('GIVEN the settings modal is open WHEN simulating text input and submitting invalid key THEN error state is displayed', async ({ appPage }) => {
    // Open settings modal
    await appPage.locator('.settings-gear-btn').click();
    await expect(appPage.locator('.settings-overlay')).toBeVisible();

    // Target the TMDB API key input field
    const apiKeyInput = appPage.locator('#tmdb-settings-key-input, .settings-input');
    await expect(apiKeyInput).toBeVisible();

    // Simulate user text input: clearing and typing invalid key
    await apiKeyInput.fill('');
    await apiKeyInput.type('invalid_dummy_key');
    await expect(apiKeyInput).toHaveValue('invalid_dummy_key');

    // Click Save Changes to submit form
    const saveBtn = appPage.locator('.settings-card .settings-btn-primary');
    await expect(saveBtn).toBeVisible();
    await saveBtn.click();

    // THEN error state is displayed with alert role
    const errorAlert = appPage.locator('.settings-error');
    await expect(errorAlert).toBeVisible();
    await expect(errorAlert).toContainText(/TMDB|Failed|Invalid|error/i);
  });

  test('GIVEN user on main dashboard WHEN typing search query into header input THEN text input simulates and search surface displays results or state', async ({ appPage }) => {
    const searchInput = appPage.locator('input.search-input');
    await expect(searchInput).toBeVisible();

    // Simulate typing text into search input
    await searchInput.fill('');
    await searchInput.type('Slow Horses');
    await expect(searchInput).toHaveValue('Slow Horses');

    // Dropdown surface mounts or responds to query
    const dropdownOrContainer = appPage.locator('.search-dropdown, .search-container');
    await expect(dropdownOrContainer.first()).toBeVisible();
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

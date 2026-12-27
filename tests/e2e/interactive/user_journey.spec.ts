import { execFileSync } from 'node:child_process';
import * as os from 'node:os';
import * as path from 'node:path';
import { test, expect } from '../fixtures/app';

const E2E_DB_PATH = path.join(os.tmpdir(), 'tellywatch-e2e', 'tellywatch-test.db');

function executeSql(sql: string) {
  execFileSync('sqlite3', [E2E_DB_PATH, `PRAGMA busy_timeout = 5000;\n${sql}`], { stdio: 'pipe' });
}

function cleanCatalog() {
  executeSql(`
    DELETE FROM tmdb_jobs;
    DELETE FROM user_watch_history;
    DELETE FROM watchlist;
    DELETE FROM show_videos;
    DELETE FROM show_providers;
    DELETE FROM show_details;
    DELETE FROM episodes;
    DELETE FROM seasons;
    DELETE FROM shows;
  `);
}

function seedCatalog() {
  cleanCatalog();
  executeSql(`
    INSERT INTO shows (id, title, release_year, overview, provider_ids, popularity)
    VALUES
    ('slow-horses', 'Slow Horses', 2022, 'British espionage drama series.', '["apple-tv-plus"]', 95.0),
    ('broadchurch', 'Broadchurch', 2013, 'British crime drama television series.', '["itvx"]', 85.0);

    INSERT INTO show_details (show_id, tagline, backdrop_url, bbfc_rating, genres, episode_run_time, status)
    VALUES
    ('slow-horses', 'Misfit spies saving Britain.', 'https://image.tmdb.org/t/p/w1280/backdrop.jpg', '15', '["Drama", "Thriller"]', 45, 'Returning Series');

    INSERT INTO show_videos (show_id, key, site, name, video_type, official)
    VALUES
    ('slow-horses', 'dQw4w9WgXcQ', 'YouTube', 'Official Trailer', 'Trailer', 1);

    INSERT INTO seasons (show_id, season_number, episode_count, name)
    VALUES
    ('slow-horses', 1, 6, 'Season 1'),
    ('slow-horses', 2, 6, 'Season 2'),
    ('broadchurch', 1, 8, 'Season 1');

    INSERT INTO episodes (show_id, season_number, episode_number, name)
    VALUES
    ('slow-horses', 1, 1, 'Episode 1'),
    ('slow-horses', 1, 2, 'Episode 2'),
    ('slow-horses', 1, 3, 'Episode 3'),
    ('slow-horses', 1, 4, 'Episode 4'),
    ('slow-horses', 1, 5, 'Episode 5'),
    ('slow-horses', 1, 6, 'Episode 6'),
    ('slow-horses', 2, 1, 'Episode 1'),
    ('slow-horses', 2, 2, 'Episode 2'),
    ('slow-horses', 2, 3, 'Episode 3'),
    ('slow-horses', 2, 4, 'Episode 4'),
    ('slow-horses', 2, 5, 'Episode 5'),
    ('slow-horses', 2, 6, 'Episode 6'),
    ('broadchurch', 1, 1, 'Episode 1'),
    ('broadchurch', 1, 2, 'Episode 2'),
    ('broadchurch', 1, 3, 'Episode 3'),
    ('broadchurch', 1, 4, 'Episode 4'),
    ('broadchurch', 1, 5, 'Episode 5'),
    ('broadchurch', 1, 6, 'Episode 6'),
    ('broadchurch', 1, 7, 'Episode 7'),
    ('broadchurch', 1, 8, 'Episode 8');
  `);
}

function seedWatchlist(showIds: string[]) {
  const values = showIds.map((id) => `('${id}')`).join(', ');
  executeSql(`INSERT INTO watchlist (show_id) VALUES ${values};`);
}

function seedWatchHistory(showId: string, seasonNumber: number, episodeNumbers: number[]) {
  const values = episodeNumbers
    .map((ep) => `('${showId}', ${seasonNumber}, ${ep})`)
    .join(', ');
  executeSql(`INSERT INTO user_watch_history (show_id, season_number, episode_number) VALUES ${values};`);
}

test.describe('interactive user journeys & closed-loop assembly', () => {
  test('GIVEN a user on the main dashboard WHEN clicking Settings THEN modal opens and displays configuration surfaces', async ({ appPage }) => {
    // Initial load: on home/discover dashboard
    await expect(appPage.locator('.settings-gear-btn')).toBeVisible();

    // Event-driven: WHEN clicking the settings button
    await appPage.locator('.settings-gear-btn').click();

    // THEN the modal dialog opens and displays subscription provider cards and configuration surfaces
    await expect(appPage.locator('.settings-overlay')).toBeVisible();
    await expect(appPage.locator('.settings-card')).toBeVisible();
    await expect(appPage.locator('.settings-tabs-nav')).toBeVisible();
    await expect(appPage.locator('.provider-toggle-grid').first()).toBeVisible();
    await appPage.locator('.settings-card [data-settings-tab="apis"]').click();
    await expect(appPage.locator('#tmdb-settings-key-input, .settings-input')).toBeVisible();
  });

  test('GIVEN the settings modal is open WHEN dismissing via close button or backdrop THEN modal closes cleanly', async ({ appPage }) => {
    // Open settings modal and switch to APIs & Feeds tab
    await appPage.locator('.settings-gear-btn').click();
    await expect(appPage.locator('.settings-overlay')).toBeVisible();
    await appPage.locator('.settings-card [data-settings-tab="apis"]').click();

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
    // Open settings modal and switch to APIs & Feeds tab
    await appPage.locator('.settings-gear-btn').click();
    await expect(appPage.locator('.settings-overlay')).toBeVisible();
    await appPage.locator('.settings-card [data-settings-tab="apis"]').click();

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
    executeSql(`INSERT OR IGNORE INTO provider_regions (provider_id, region) SELECT id, 'GB' FROM all_providers;`);
    await appPage.reload();
    await expect(appPage.locator('.settings-gear-btn')).toBeVisible();

    // Open settings modal and switch to APIs & Feeds tab
    await appPage.locator('.settings-gear-btn').click();
    await expect(appPage.locator('.settings-overlay')).toBeVisible();
    await appPage.locator('.settings-card [data-settings-tab="apis"]').click();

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

    // Clean up: toggle Netflix UK back off so subsequent tests start with default subscription state
    await netflixSwitchAfterReload.click();
    await expect(netflixSwitchAfterReload).not.toHaveClass(/active/);
    await appPage.waitForResponse((resp) => resp.url().includes('/api/v1/config/subscriptions') && resp.status() === 200);
    executeSql(`DELETE FROM provider_regions WHERE provider_id NOT IN ('bbc_iplayer', 'itvx', 'channel4');`);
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

  test('GIVEN an empty watchlist WHEN user navigates to #watchlist THEN a calm "Your Watchlist is Empty" screen SHALL be visible with class .watchlist-container', async ({ appPage }) => {
    cleanCatalog();
    const watchlistTab = appPage.locator('a.nav-tab[href="#watchlist"]');
    await expect(watchlistTab).toBeVisible();
    await watchlistTab.click();

    await expect(appPage).toHaveURL(/.*#\/?watchlist/);
    await expect(appPage.locator('.watchlist-container')).toBeVisible();
    const emptyState = appPage.locator('.watchlist-empty-state');
    await expect(emptyState).toBeVisible();
    await expect(emptyState).toContainText(/Your Watchlist is Empty/i);
  });

  test('GIVEN shows in the watchlist WHEN the page loads THEN in-progress shows SHALL appear first, displaying their next unwatched episode', async ({ appPage }) => {
    seedCatalog();
    seedWatchlist(['broadchurch', 'slow-horses']);
    seedWatchHistory('slow-horses', 1, [1, 2, 3, 4, 5, 6]);

    try {
      await appPage.goto('/#watchlist');
      await expect(appPage.locator('.watchlist-container')).toBeVisible();
      await expect(appPage.locator('.watchlist-grid')).toBeVisible();

      const cards = appPage.locator('.watchlist-card-wrapper');
      await expect(cards).toHaveCount(2);

      // In-progress show ("Slow Horses") appears first, displaying S2:E1 • Episode 1
      const firstCard = cards.nth(0);
      await expect(firstCard).toHaveAttribute('data-show-id', 'slow-horses');
      await expect(firstCard.locator('.card-subtitle')).toContainText('S2:E1 • Episode 1');

      // Unstarted show ("Broadchurch") appears second, displaying S1:E1 • Episode 1
      const secondCard = cards.nth(1);
      await expect(secondCard).toHaveAttribute('data-show-id', 'broadchurch');
      await expect(secondCard.locator('.card-subtitle')).toContainText('S1:E1 • Episode 1');
    } finally {
      cleanCatalog();
    }
  });

  test('GIVEN a show on the watchlist WHEN the user clicks "Reset Progress" on show detail THEN all episodes return to unwatched and the watchlist card updates immediately', async ({ appPage }) => {
    seedCatalog();
    seedWatchlist(['slow-horses']);
    seedWatchHistory('slow-horses', 1, [1, 2, 3, 4, 5, 6]);

    try {
      await appPage.goto('/#watchlist');
      await expect(appPage.locator('.watchlist-container')).toBeVisible();

      const card = appPage.locator('.watchlist-card-wrapper[data-show-id="slow-horses"]');
      await expect(card).toBeVisible();
      await expect(card.locator('.card-subtitle')).toContainText('S2:E1 • Episode 1');

      // Navigate to Show Detail page and click Reset Progress in HeroBanner
      await card.click();
      await expect(appPage).toHaveURL(/.*#(shows|show)\/slow-horses/);
      await expect(appPage.locator('.show-detail-container')).toBeVisible();

      const resetBtn = appPage.locator('.hero-reset-progress-btn.btn-reset-progress');
      await expect(resetBtn).toBeVisible();
      await resetBtn.click();

      // Return to watchlist and verify progress resets and up next returns to S1:E1
      await appPage.goto('/#watchlist');
      await expect(appPage.locator('.watchlist-container')).toBeVisible();
      const updatedCard = appPage.locator('.watchlist-card-wrapper[data-show-id="slow-horses"]');
      await expect(updatedCard.locator('.card-subtitle')).toContainText('S1:E1 • Episode 1');
      await expect(updatedCard.locator('.card-progress-bar')).toHaveCount(0);
    } finally {
      cleanCatalog();
    }
  });

  test('GIVEN the end-to-end user walkthrough WHEN a user searches for a show, navigates to details, views trailer, adds to watchlist, and marks episodes watched THEN the UI responds through browser clicks alone without direct API calls', async ({ appPage }) => {
    seedCatalog();

    try {
      // 1. Search for a show: user types query in header search input
      const searchInput = appPage.locator('input.search-input');
      await expect(searchInput).toBeVisible();
      await searchInput.fill('');
      await searchInput.type('Slow Horses');

      // Dropdown appears displaying the matching show
      const searchItem = appPage.locator('.search-result-card[data-id="slow-horses"]');
      await expect(searchItem).toBeVisible();
      await expect(searchItem.locator('.search-result-title')).toContainText('Slow Horses');

      // 2. Click the search result item to navigate to the show detail page
      await searchItem.click();
      await expect(appPage).toHaveURL(/.*#(shows|show)\/slow-horses/);
      await expect(appPage.locator('.show-detail-container')).toBeVisible();

      // Verify trailer modal: click "Watch Trailer", verify modal iframe with youtube-nocookie, then close via Escape
      const watchTrailerBtn = appPage.locator('.watch-trailer-btn');
      await expect(watchTrailerBtn).toBeVisible();
      await watchTrailerBtn.click();

      const trailerModal = appPage.locator('.trailer-modal-overlay');
      await expect(trailerModal).toBeVisible();
      const iframe = trailerModal.locator('iframe.trailer-iframe');
      await expect(iframe).toBeVisible();
      await expect(iframe).toHaveAttribute('src', 'https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?autoplay=1');

      // Dismiss modal via Escape key press (satisfies BDD Scenario 1)
      await appPage.keyboard.press('Escape');
      await expect(trailerModal).toBeHidden();

      // Reopen and test close button as well
      await watchTrailerBtn.click();
      await expect(trailerModal).toBeVisible();
      const closeTrailerBtn = trailerModal.locator('.trailer-modal-close');
      await expect(closeTrailerBtn).toBeVisible();
      await closeTrailerBtn.click();
      await expect(trailerModal).toBeHidden();

      // 3. Add show to watchlist via show detail hero toggle button
      const watchlistToggleBtn = appPage.locator('.watchlist-toggle-btn');
      await expect(watchlistToggleBtn).toBeVisible();
      await watchlistToggleBtn.click();
      await expect(watchlistToggleBtn).toContainText('In Watchlist');

      // 4. Navigate to Watchlist view
      const watchlistTab = appPage.locator('a.nav-tab[href="#watchlist"]');
      await watchlistTab.click();
      await expect(appPage).toHaveURL(/.*#\/?watchlist/);
      await expect(appPage.locator('.watchlist-container')).toBeVisible();

      // Card renders with initial unstarted state -> S1:E1 • Episode 1
      const card = appPage.locator('.watchlist-card-wrapper[data-show-id="slow-horses"]');
      await expect(card).toBeVisible();
      await expect(card.locator('.card-subtitle')).toContainText('S1:E1 • Episode 1');

      // 5. Navigate to show detail page and mark Season 1 watched via season tab tick button
      await appPage.goto('/#show/slow-horses');
      await expect(appPage.locator('.show-detail-container')).toBeVisible();

      const season1Tab = appPage.locator('.season-tab-btn[data-season-number="1"]');
      await expect(season1Tab).toBeVisible();
      const markSeason1Btn = season1Tab.locator('.season-mark-watched-btn');
      await expect(markSeason1Btn).toBeVisible();
      await markSeason1Btn.click();

      // 6. Select Season 2 tab and verify episode watch toggle on season episode grid
      const season2Tab = appPage.locator('.season-tab-btn[data-season-number="2"]');
      await expect(season2Tab).toBeVisible();
      await season2Tab.click();

      const s2ep1Card = appPage.locator('.episode-card[data-episode-number="1"]');
      await expect(s2ep1Card).toBeVisible();
      const s2ep1Toggle = s2ep1Card.locator('.episode-watch-toggle');
      await expect(s2ep1Toggle).toBeVisible();
      await s2ep1Toggle.click();
      await expect(s2ep1Toggle).toHaveClass(/watched/);

      // 7. Return to Watchlist view to verify the closed user loop (RE-79, RE-81)
      const returnWatchlistTab = appPage.locator('a.nav-tab[href="#watchlist"]');
      await returnWatchlistTab.click();
      await expect(appPage).toHaveURL(/.*#\/?watchlist/);
      await expect(appPage.locator('.watchlist-container')).toBeVisible();

      // Verify PureShowCard displays updated progress (7 of 12 episodes = 58%) and up-next episode (S2:E2 • Episode 2)
      const watchlistCard = appPage.locator('.watchlist-card-wrapper[data-show-id="slow-horses"]');
      await expect(watchlistCard).toBeVisible();
      await expect(watchlistCard.locator('.card-subtitle')).toContainText('S2:E2 • Episode 2');
      const updatedProgressFill = watchlistCard.locator('.card-progress-bar-fill');
      await expect(updatedProgressFill).toHaveAttribute('style', /width:\s*58(\.\d+)?%/);
    } finally {
      cleanCatalog();
    }
  });

  test('GIVEN an unhydrated show viewed on #/shows/:id WHEN priority hydration finishes THEN the page SHALL reactively display BBFC badge, providers, and season accordions', async ({ appPage }) => {
    cleanCatalog();
    executeSql(`
      INSERT INTO shows (id, title, release_year, overview, provider_ids, popularity)
      VALUES
      ('unhydrated-show', 'Unhydrated Show', 2024, 'Show awaiting deep metadata hydration.', '[]', 75.0);
    `);

    try {
      await appPage.goto('/#show/unhydrated-show');
      await expect(appPage.locator('.show-detail-container')).toBeVisible();
      await expect(appPage.locator('.hero-title')).toContainText('Unhydrated Show');

      // Initially unhydrated: BBFC badge is unrated, no providers, empty season tabs
      await expect(appPage.locator('.bbfc-unrated')).toBeVisible();
      await expect(appPage.locator('.provider-launch-btn')).toHaveCount(0);
      await expect(appPage.locator('.season-tab-btn')).toHaveCount(0);

      // Hydration finishes in background (metadata arrived from TMDB)
      executeSql(`
        INSERT INTO show_details (show_id, tagline, backdrop_url, bbfc_rating, genres, episode_run_time, status)
        VALUES
        ('unhydrated-show', 'Now fully hydrated.', 'https://image.tmdb.org/t/p/w1280/unhydrated.jpg', '12', '["Drama"]', 50, 'Returning Series');

        INSERT INTO show_videos (show_id, key, site, name, video_type, official)
        VALUES
        ('unhydrated-show', 'dQw4w9WgXcQ', 'YouTube', 'Official Teaser', 'Trailer', 1);

        INSERT INTO show_providers (show_id, provider_id, provider_name, url)
        VALUES
        ('unhydrated-show', 'bbc_iplayer', 'BBC iPlayer', 'https://www.bbc.co.uk/iplayer');

        INSERT INTO seasons (show_id, season_number, episode_count, name)
        VALUES
        ('unhydrated-show', 1, 4, 'Season 1');

        INSERT INTO episodes (show_id, season_number, episode_number, name)
        VALUES
        ('unhydrated-show', 1, 1, 'Pilot'),
        ('unhydrated-show', 1, 2, 'Chapter Two'),
        ('unhydrated-show', 1, 3, 'Chapter Three'),
        ('unhydrated-show', 1, 4, 'Season Finale');
      `);

      // Reactive polling in ShowDetailPage updates the page without full page reload
      await expect(appPage.locator('.bbfc-badge.bbfc-12')).toBeVisible({ timeout: 10000 });
      await expect(appPage.locator('.bbfc-badge.bbfc-12')).toContainText('12');
      await expect(appPage.locator('.watch-trailer-btn')).toBeVisible();
      await expect(appPage.locator('.provider-launcher')).toBeVisible();
      await expect(appPage.locator('.provider-direct-link')).toBeVisible();
      await expect(appPage.locator('.provider-direct-link')).toContainText('BBC iPlayer');
      const season1Tab = appPage.locator('.season-tab-btn[data-season-number="1"]');
      await expect(season1Tab).toBeVisible();
      await expect(season1Tab.locator('.season-tab-name')).toContainText('Season 1');
      await expect(season1Tab.locator('.season-episode-count-badge')).toContainText('4 Eps');
    } finally {
      cleanCatalog();
    }
  });

  test('GIVEN a show without a trailer WHEN navigating to its detail page THEN "Watch Trailer" button is hidden without shifting layout', async ({ appPage }) => {
    seedCatalog();

    try {
      await appPage.goto('/#show/broadchurch');
      await expect(appPage.locator('.show-detail-container')).toBeVisible();
      await expect(appPage.locator('.trailer-btn-placeholder')).toBeAttached();
      await expect(appPage.locator('.watch-trailer-btn')).toHaveCount(0);
    } finally {
      cleanCatalog();
    }
  });

  test('GIVEN the application header, WHEN an automated user hovers over the ambient status dot, THEN the telemetry card displays valid completion metrics for Catalog and Queue', async ({ appPage }) => {
    // Locate the ambient dot indicator in the header
    const ambientDot = appPage.locator('.ambient-dot-indicator');
    await expect(ambientDot).toBeVisible();

    // Verify initial ambient dot is attached
    await expect(ambientDot.locator('.status-dot.ambient-status-dot')).toBeAttached();

    // Before hover, the telemetry card should not be visible
    const telemetryCard = appPage.locator('.telemetry-card#worker-telemetry');
    await expect(telemetryCard).toBeHidden();

    // Event: Hover over the ambient telemetry indicator
    await ambientDot.hover();

    // Observable Outcome: Telemetry card opens and displays metrics
    await expect(telemetryCard).toBeVisible();
    await expect(telemetryCard.locator('.telemetry-metric')).toHaveCount(3);
    await expect(telemetryCard).toContainText('Shows Indexed');
    await expect(telemetryCard).toContainText('Queue');
    await expect(telemetryCard).toContainText('Engine');
    await expect(telemetryCard).toContainText('SQLite WAL');

    // Verify last sync display
    await expect(telemetryCard.locator('.telemetry-last-sync')).toBeVisible();
    await expect(telemetryCard.locator('.telemetry-last-sync')).toContainText(/Last sync:/);

    // Verify unhover dismisses the card
    await appPage.mouse.move(0, 0);
    await expect(telemetryCard).toBeHidden();

    // Verify keyboard accessibility (focusin / focusout)
    await ambientDot.focus();
    await expect(telemetryCard).toBeVisible();
    await ambientDot.blur();
    await expect(telemetryCard).toBeHidden();
  });

  test('GIVEN a running TellyWatch application, WHEN an end-to-end user journey executes, THEN poster clicks navigate to #/shows/:id and render rich details without screen flicker or skeleton flashing', async ({ appPage }) => {
    seedCatalog();
    seedWatchlist(['slow-horses']);

    try {
      // Navigate to Watchlist view
      await appPage.goto('/#watchlist');
      await expect(appPage.locator('.watchlist-container')).toBeVisible();

      // Find the card and poster for 'slow-horses'
      const card = appPage.locator('.watchlist-card-wrapper[data-show-id="slow-horses"]');
      await expect(card).toBeVisible();
      const posterWrapper = card.locator('.poster-wrapper');
      await expect(posterWrapper).toBeVisible();

      // Click the show card poster
      await posterWrapper.click();

      // Observable URL transition to show detail
      await expect(appPage).toHaveURL(/.*#(shows|show)\/slow-horses/);

      // Verify immediate render of rich details without screen flicker or empty state
      const detailContainer = appPage.locator('.show-detail-container[data-show-id="slow-horses"]');
      await expect(detailContainer).toBeVisible();
      await expect(detailContainer.locator('.show-detail-empty')).toHaveCount(0);
      await expect(detailContainer.locator('.hero-title')).toContainText('Slow Horses');
      await expect(detailContainer.locator('.hero-banner')).toBeVisible();
      await expect(detailContainer.locator('.bbfc-badge')).toBeVisible();
      await expect(detailContainer.locator('.season-accordion-section')).toBeVisible();

      // Direct navigation to #/shows/:id route format
      await appPage.goto('/#shows/slow-horses');
      await expect(appPage.locator('.show-detail-container[data-show-id="slow-horses"]')).toBeVisible();
      await expect(appPage.locator('.hero-title')).toContainText('Slow Horses');

      // Verify back navigation returns to home cleanly
      const backLink = appPage.locator('.detail-back-link');
      await expect(backLink).toBeVisible();
      await backLink.click();
      await expect(appPage).toHaveURL(/.*#\/?home/);
    } finally {
      cleanCatalog();
    }
  });

  test('GIVEN a show with upcoming next_episode_to_air and in-progress season WHEN viewing show detail THEN in-progress season is expanded by default, collapses and re-expands on header click, episode completion flips season badge to Caught Up, and hero displays countdown', async ({ appPage }) => {
    cleanCatalog();
    executeSql(`
      INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES ('apple_tv_plus', 'Apple TV+', 'subscription');
      INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('apple_tv_plus', 1);

      INSERT INTO shows (id, title, release_year, overview, provider_ids, popularity)
      VALUES
      ('slow-horses', 'Slow Horses', 2022, 'British espionage drama series.', '["apple-tv-plus"]', 95.0);

      INSERT INTO show_details (show_id, tagline, backdrop_url, bbfc_rating, genres, episode_run_time, status, next_episode_to_air)
      VALUES
      ('slow-horses', 'Misfit spies saving Britain.', 'https://image.tmdb.org/t/p/w1280/backdrop.jpg', '15', '["Drama", "Thriller"]', 45, 'Returning Series',
       '{"season_number": 2, "episode_number": 3, "name": "Penny for Your Thoughts", "air_date": "2099-11-20"}');

      INSERT INTO seasons (show_id, season_number, episode_count, name)
      VALUES
      ('slow-horses', 1, 3, 'Season 1'),
      ('slow-horses', 2, 3, 'Season 2');

      INSERT INTO episodes (show_id, season_number, episode_number, name)
      VALUES
      ('slow-horses', 1, 1, 'Failure is Contagious'),
      ('slow-horses', 1, 2, 'Work Drinks'),
      ('slow-horses', 1, 3, 'Bad Tradecraft'),
      ('slow-horses', 2, 1, 'Last Stop'),
      ('slow-horses', 2, 2, 'Work Moves'),
      ('slow-horses', 2, 3, 'Penny for Your Thoughts');
    `);

    // S1 all 3 watched (Completed). S2 Episode 1 watched (InProgress since Ep 2 is unwatched, Ep 3 is upcoming)
    seedWatchHistory('slow-horses', 1, [1, 2, 3]);
    seedWatchHistory('slow-horses', 2, [1]);

    try {
      await appPage.goto('/#show/slow-horses');
      const detailContainer = appPage.locator('.show-detail-container[data-show-id="slow-horses"]');
      await expect(detailContainer).toBeVisible();

      // (c) Hero shows next-episode-countdown on #/show/:id with Midnight theme styling
      const countdown = detailContainer.locator('.next-episode-countdown');
      await expect(countdown).toBeVisible();
      await expect(countdown).toContainText('Penny for Your Thoughts');
      await expect(countdown).toContainText('Airs Fri, 20 Nov (2099-11-20)');
      await expect(countdown).toHaveCSS('display', 'flex');
      await expect(countdown.locator('.next-episode-tag')).toHaveCSS('text-transform', 'uppercase');
      await expect(countdown.locator('.next-episode-badge')).toBeVisible();
      await expect(countdown.locator('.next-episode-title')).toBeVisible();
      await expect(countdown.locator('.next-episode-air-date')).toBeVisible();

      // (a) In-progress season (Season 2) renders selected by default
      const s2Tab = detailContainer.locator('.season-tab-btn[data-season-number="2"]');
      const s1Tab = detailContainer.locator('.season-tab-btn[data-season-number="1"]');
      await expect(s2Tab).toBeVisible();
      await expect(s1Tab).toBeVisible();

      await expect(s2Tab).toHaveAttribute('aria-selected', 'true');
      await expect(s1Tab).toHaveAttribute('aria-selected', 'false');

      // Switching tabs updates active selection cleanly
      await s1Tab.click();
      await expect(s1Tab).toHaveAttribute('aria-selected', 'true');
      await expect(s2Tab).toHaveAttribute('aria-selected', 'false');

      await s2Tab.click();
      await expect(s2Tab).toHaveAttribute('aria-selected', 'true');

      // (b) Episode toggle completing aired episodes flips season badge to Caught Up
      const s2Ep2Card = detailContainer.locator('.episode-card[data-episode-number="2"]');
      await expect(s2Ep2Card).toBeVisible();
      const s2Ep2Toggle = s2Ep2Card.locator('.episode-watch-toggle');
      await s2Ep2Toggle.click();
      await expect(s2Ep2Toggle).toHaveClass(/watched/);

      // Status badge in Season 2 tab flips to Caught Up
      const s2Badge = s2Tab.locator('.season-status-badge.badge-caught-up');
      await expect(s2Badge).toBeAttached();
      await expect(s2Badge).toContainText('Caught Up');

      // In addition, hero caught-up badge becomes visible and styled
      const heroCaughtUp = detailContainer.locator('.hero-caught-up-badge.badge-caught-up');
      await expect(heroCaughtUp).toBeVisible();
      await expect(heroCaughtUp).toContainText('Caught Up');
      await expect(heroCaughtUp).toHaveCSS('display', 'flex');
      await expect(heroCaughtUp).toHaveCSS('text-transform', 'uppercase');

      // (d) Untoggle episode, then verify "Mark Season Watched" propagates to Hero Caught Up badge
      await s2Ep2Toggle.click();
      await expect(s2Ep2Toggle).toHaveClass(/unwatched/);
      await expect(detailContainer.locator('.hero-caught-up-badge.badge-caught-up')).toHaveCount(0);

      const markWatchedBtn = s2Tab.locator('.season-mark-watched-btn');
      await expect(markWatchedBtn).toBeVisible();
      await markWatchedBtn.click();

      // After clicking "Mark Season Watched", Season 2 tab and HeroBanner both display Caught Up
      await expect(s2Badge).toBeAttached();
      await expect(s2Badge).toContainText('Caught Up');
      await expect(heroCaughtUp).toBeVisible();
      await expect(heroCaughtUp).toContainText('Caught Up');
    } finally {
      executeSql(`INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('apple_tv_plus', 0);`);
      cleanCatalog();
    }
  });

  test('GIVEN real-world UK availability cases (all §4.4 shows, all 6 categories, filter pills, and detail alignment) WHEN viewing Home, Watchlist, and Show Detail THEN card badges, categories, Home Up Next, and Detail pages align completely', async ({ appPage }) => {
    cleanCatalog();
    executeSql(`
      INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES
        ('bbc_iplayer', 'BBC iPlayer', 'free_to_air'),
        ('netflix_uk', 'Netflix UK', 'subscription'),
        ('prime_video_uk', 'Prime Video UK', 'subscription'),
        ('disney_plus_uk', 'Disney+ UK', 'subscription'),
        ('paramount_plus', 'Paramount+', 'subscription'),
        ('sky_tv', 'Sky TV', 'subscription'),
        ('now_tv', 'NOW', 'subscription');

      INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES
        ('bbc_iplayer', 1),
        ('netflix_uk', 1),
        ('prime_video_uk', 1),
        ('disney_plus_uk', 1),
        ('paramount_plus', 1),
        ('sky_tv', 1),
        ('now_tv', 0);

      INSERT INTO shows (id, title, origin_country, original_network, provider_ids, popularity) VALUES
        ('226637', 'High Potential', 'US', 'ABC', '["disney_plus_uk"]', 98.0),
        ('114461', 'Ahsoka', 'US', 'Disney+', '["disney_plus_uk"]', 94.0),
        ('113962', 'Lioness', 'US', 'Paramount+', '["paramount_plus", "itvx"]', 96.0),
        ('114922', 'Citadel', 'US', 'Prime Video', '["prime_video_uk"]', 92.0),
        ('12786', 'Murdoch Mysteries', 'CA', 'CBC Television', '["sky_tv"]', 90.0),
        ('81723', 'The Gilded Age', 'US', 'HBO', '["sky_tv"]', 89.0),
        ('244978', 'Return to Paradise', 'AU', 'BBC One', '["bbc_iplayer", "sky_tv"]', 88.0),
        ('84773', 'The Rings of Power', 'US', 'Prime Video', '["prime_video_uk"]', 95.0),
        ('245703', 'Dept. Q', 'GB', 'Netflix', '["netflix_uk"]', 86.0),
        ('111110', 'ONE PIECE', 'US', 'Netflix', '["netflix_uk"]', 85.0),
        ('20101', 'Foreign Archive', 'CA', 'CBC Television', '["sky_tv"]', 75.0),
        ('99001', 'Now Only Show', 'GB', 'NOW', '["now_tv"]', 70.0),
        ('1396', 'Breaking Bad', 'US', 'AMC', '["netflix_uk"]', 99.0);

      INSERT INTO show_details (show_id, status, next_episode_season, next_episode_number, next_episode_name, next_episode_air_date) VALUES
        ('226637', 'Returning Series', 3, 1, 'Garage Band', '2027-01-05'),
        ('114461', 'Returning Series', 2, 1, 'Episode 1', '2027-01-20'),
        ('113962', 'Returning Series', NULL, NULL, NULL, NULL),
        ('114922', 'Returning Series', NULL, NULL, NULL, NULL),
        ('12786', 'Returning Series', 20, 5, 'Upcoming CA Episode', '2099-11-23'),
        ('81723', 'Returning Series', 4, 3, 'Future HBO Episode', '2099-11-23'),
        ('244978', 'Returning Series', NULL, NULL, NULL, NULL),
        ('84773', 'Returning Series', NULL, NULL, NULL, NULL),
        ('245703', 'Returning Series', NULL, NULL, NULL, NULL),
        ('111110', 'Returning Series', NULL, NULL, NULL, NULL),
        ('20101', 'Returning Series', NULL, NULL, NULL, NULL),
        ('99001', 'Returning Series', NULL, NULL, NULL, NULL),
        ('1396', 'Ended', NULL, NULL, NULL, NULL);

      INSERT INTO show_providers (show_id, provider_id, provider_name, url, region) VALUES
        ('226637', 'disney_plus_uk', 'Disney+ UK', 'https://disneyplus.com/hp', 'GB'),
        ('114461', 'disney_plus_uk', 'Disney+ UK', 'https://disneyplus.com/ahsoka', 'GB'),
        ('113962', 'paramount_plus', 'Paramount+', 'https://paramountplus.com/lioness', 'GB'),
        ('114922', 'prime_video_uk', 'Prime Video UK', 'https://amazon.co.uk/citadel', 'GB'),
        ('12786', 'sky_tv', 'Sky TV', 'https://sky.com/murdoch', 'GB'),
        ('81723', 'sky_tv', 'Sky TV', 'https://sky.com/gilded', 'GB'),
        ('244978', 'bbc_iplayer', 'BBC iPlayer', 'https://bbc.co.uk/rtp', 'GB'),
        ('84773', 'prime_video_uk', 'Prime Video UK', 'https://amazon.co.uk/rop', 'GB'),
        ('245703', 'netflix_uk', 'Netflix UK', 'https://netflix.com/deptq', 'GB'),
        ('111110', 'netflix_uk', 'Netflix UK', 'https://netflix.com/onepiece', 'GB'),
        ('20101', 'sky_tv', 'Sky TV', 'https://sky.com/foreign-archive', 'GB'),
        ('99001', 'now_tv', 'NOW', 'https://nowtv.com/show', 'GB'),
        ('1396', 'netflix_uk', 'Netflix UK', 'https://netflix.com/bb', 'GB');

      INSERT INTO seasons (show_id, season_number, episode_count, name) VALUES
        ('226637', 1, 1, 'Season 1'),
        ('226637', 2, 1, 'Season 2'),
        ('226637', 3, 1, 'Season 3'),
        ('114461', 0, 1, 'Specials'),
        ('114461', 1, 1, 'Season 1'),
        ('114461', 2, 1, 'Season 2'),
        ('113962', 1, 1, 'Season 1'),
        ('113962', 2, 1, 'Season 2'),
        ('113962', 3, 1, 'Season 3'),
        ('114922', 1, 1, 'Season 1'),
        ('114922', 2, 1, 'Season 2'),
        ('12786', 19, 1, 'Season 19'),
        ('12786', 20, 1, 'Season 20'),
        ('81723', 0, 1, 'Specials'),
        ('81723', 3, 1, 'Season 3'),
        ('81723', 4, 1, 'Season 4'),
        ('244978', 1, 1, 'Season 1'),
        ('244978', 2, 1, 'Season 2'),
        ('84773', 0, 1, 'Specials'),
        ('84773', 1, 1, 'Season 1'),
        ('84773', 3, 2, 'Season 3'),
        ('245703', 1, 1, 'Season 1'),
        ('245703', 2, 1, 'Season 2'),
        ('111110', 1, 1, 'Season 1'),
        ('111110', 2, 1, 'Season 2'),
        ('111110', 3, 1, 'Season 3'),
        ('20101', 1, 1, 'Season 1'),
        ('20101', 2, 1, 'Season 2'),
        ('99001', 1, 1, 'Season 1'),
        ('1396', 0, 1, 'Specials'),
        ('1396', 1, 1, 'Season 1');

      INSERT INTO episodes (show_id, season_number, episode_number, name, air_date) VALUES
        ('226637', 1, 1, 'Pilot', '2024-09-17'),
        ('226637', 2, 1, 'S2 Premier', '2025-09-16'),
        ('226637', 3, 1, 'Garage Band', '2027-01-05'),
        ('114461', 0, 1, 'Fan Celebration', '2023-08-22'),
        ('114461', 1, 1, 'Part One: Master and Apprentice', '2023-08-22'),
        ('114461', 2, 1, 'Episode 1', '2027-01-20'),
        ('113962', 1, 1, 'Sacrificial Soldiers', '2023-07-23'),
        ('113962', 2, 1, 'Beware the Old Soldier', '2024-10-27'),
        ('113962', 3, 1, 'The Spider and the Fly', '2026-08-02'),
        ('114922', 1, 1, 'The Human Enigma', '2023-04-27'),
        ('114922', 2, 1, 'Baked Alaskas', '2026-05-06'),
        ('12786', 19, 1, 'S19 Opener', '2025-10-06'),
        ('12786', 20, 1, 'The Maltese Falconer', '2026-10-05'),
        ('81723', 0, 1, 'Behind the Gilded Curtain', '2024-01-01'),
        ('81723', 3, 1, 'Who Is in Charge Here?', '2025-06-22'),
        ('81723', 4, 1, 'Ring the Bells', '2026-09-01'),
        ('244978', 1, 1, 'Riptide', '2024-11-01'),
        ('244978', 2, 1, 'S2 Drop', '2026-11-06'),
        ('84773', 0, 1, 'Behind the Scenes Special', '2022-09-01'),
        ('84773', 1, 1, 'Shadow of the Past', '2022-09-02'),
        ('84773', 3, 1, 'S3 Opening', '2026-11-11'),
        ('84773', 3, 5, 'S3 Finale Drop', DATE('now')),
        ('245703', 1, 1, 'Episode 1', '2025-05-29'),
        ('245703', 2, 1, 'TBA Future Placeholder', NULL),
        ('111110', 1, 1, 'Romance Dawn', '2023-08-31'),
        ('111110', 2, 1, 'The Beginning of the End', '2026-03-10'),
        ('111110', 3, 1, 'TBA S3 Stub', NULL),
        ('20101', 1, 1, 'Prior Season Ep 1', '2024-05-01'),
        ('20101', 2, 1, 'Unconfirmed Latest Ep', '2026-10-05'),
        ('99001', 1, 1, 'Locked Episode', '2026-10-10'),
        ('1396', 0, 1, 'Special Featurette', '2013-01-01'),
        ('1396', 1, 1, 'Pilot', '2008-01-20');
    `);
    seedWatchlist([
      '226637', '114461', '113962', '114922', '12786', '81723',
      '244978', '84773', '245703', '111110', '20101', '99001', '1396',
    ]);
    seedWatchHistory('226637', 1, [1]);
    seedWatchHistory('226637', 2, [1]);
    seedWatchHistory('114461', 1, [1]);
    seedWatchHistory('113962', 1, [1]);
    seedWatchHistory('113962', 2, [1]);
    seedWatchHistory('114922', 1, [1]);
    seedWatchHistory('114922', 2, [1]);
    seedWatchHistory('12786', 19, [1]);
    seedWatchHistory('81723', 3, [1]);
    seedWatchHistory('244978', 1, [1]);
    seedWatchHistory('84773', 1, [1]);
    seedWatchHistory('245703', 1, [1]);
    seedWatchHistory('111110', 1, [1]);
    seedWatchHistory('111110', 2, [1]);
    seedWatchHistory('1396', 1, [1]);

    try {
      // 1. Verify Home "Up Next" row
      await appPage.goto('/#home');
      const upNextRow = appPage.locator('#up-next-row');
      await expect(upNextRow).toBeVisible();
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="113962"]')).toBeVisible();
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="244978"]')).toBeVisible();
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="84773"]')).toBeVisible();
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="84773"] .card-subtitle')).toContainText('S3:E1');
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="114922"]')).toHaveCount(0);
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="226637"]')).toHaveCount(0);
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="114461"]')).toHaveCount(0);
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="12786"]')).toHaveCount(0);
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="81723"]')).toHaveCount(0);
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="245703"]')).toHaveCount(0);
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="111110"]')).toHaveCount(0);
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="20101"]')).toHaveCount(0);
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="99001"]')).toHaveCount(0);
      await expect(upNextRow.locator('.scroll-card-wrapper[data-show-id="1396"]')).toHaveCount(0);

      // 2. Verify Watchlist active grid, collapsible Caught Up bar, and Completed archive
      await appPage.goto('/#watchlist');
      await expect(appPage.locator('.watchlist-container')).toBeVisible();

      const activeCards = appPage.locator('.watchlist-active-section .watchlist-card-wrapper');
      await expect(activeCards).toHaveCount(7);
      const activeIds = await activeCards.evaluateAll((els) =>
        els.map((el) => el.getAttribute('data-show-id')),
      );
      // Active Grid Priority Order:
      // Tier 0: ReadyInProgress (Lioness, Return to Paradise, Rings of Power)
      // Tier 1: ReadyUnstarted (Foreign Archive 20101 back-catalogue)
      // Tier 2: AiringSoon sorted soonest date first (High Potential 2027-01-05 before Ahsoka 2027-01-20)
      // Tier 4: NotOnYourServices (Now Only Show 99001)
      expect(activeIds.slice(0, 3).sort()).toEqual(['113962', '244978', '84773']);
      expect(activeIds[3]).toBe('20101');
      expect(activeIds.slice(4, 6)).toEqual(['226637', '114461']);
      expect(activeIds[6]).toBe('99001');

      const hpCard = appPage.locator('.watchlist-active-section .watchlist-card-wrapper[data-show-id="226637"]');
      await expect(hpCard.locator('.card-subtitle')).toContainText('S3:E1 • Garage Band');
      await expect(hpCard.locator('.card-drop-badge')).toContainText('Drops Tue, 5 Jan');

      const ahsokaCard = appPage.locator('.watchlist-active-section .watchlist-card-wrapper[data-show-id="114461"]');
      await expect(ahsokaCard.locator('.card-subtitle')).toContainText('S2:E1 • Episode 1');
      await expect(ahsokaCard.locator('.card-drop-badge')).toContainText('Drops Wed, 20 Jan');

      const lionessCard = appPage.locator('.watchlist-active-section .watchlist-card-wrapper[data-show-id="113962"]');
      await expect(lionessCard.locator('.card-subtitle')).toContainText('S3:E1 • The Spider and the Fly');
      await expect(lionessCard.locator('.card-available-badge')).toContainText('Available Now');

      // Collapsible "Caught Up" line sits right above "Ended & Completed" and holds caught-up shows without a confirmed UK drop
      const caughtUpSection = appPage.locator('.watchlist-caught-up-section');
      await expect(caughtUpSection).toBeVisible();
      await expect(caughtUpSection.locator('.watchlist-caught-up-toggle-btn')).toContainText('5 shows');
      await expect(caughtUpSection.locator('.watchlist-card-wrapper')).toHaveCount(0);
      await caughtUpSection.locator('.watchlist-caught-up-toggle-btn').click();
      await expect(caughtUpSection.locator('.watchlist-card-wrapper')).toHaveCount(5);

      const caughtUpIds = await caughtUpSection.locator('.watchlist-card-wrapper').evaluateAll((els) =>
        els.map((el) => el.getAttribute('data-show-id')),
      );
      // Sorted A-Z: Citadel (114922), Dept. Q (245703), Murdoch Mysteries (12786), ONE PIECE (111110), The Gilded Age (81723)
      expect(caughtUpIds).toEqual(['114922', '245703', '12786', '111110', '81723']);

      const citadelCard = caughtUpSection.locator('.watchlist-card-wrapper[data-show-id="114922"]');
      await expect(citadelCard.locator('.card-up-next-badge')).toHaveCount(0);

      const murdochCard = caughtUpSection.locator('.watchlist-card-wrapper[data-show-id="12786"]');
      await expect(murdochCard.locator('.card-subtitle')).toContainText('S20:E1 • The Maltese Falconer');
      await expect(murdochCard.locator('.card-origin-date-badge')).toContainText('CA Aired: 2026-10-05 • UK Date TBA');

      const gildedCard = caughtUpSection.locator('.watchlist-card-wrapper[data-show-id="81723"]');
      await expect(gildedCard.locator('.card-subtitle')).toContainText('S4:E1 • Ring the Bells');
      await expect(gildedCard.locator('.card-origin-date-badge')).toContainText('US Aired: 2026-09-01 • UK Date TBA');

      const deptQCard = caughtUpSection.locator('.watchlist-card-wrapper[data-show-id="245703"]');
      await expect(deptQCard.locator('.card-up-next-badge')).toHaveCount(0);

      const onePieceCard = caughtUpSection.locator('.watchlist-card-wrapper[data-show-id="111110"]');
      await expect(onePieceCard.locator('.card-up-next-badge')).toHaveCount(0);

      // Completed Ended Archive section contains Breaking Bad (1396)
      const archiveSection = appPage.locator('.watchlist-archive-section:not(.watchlist-caught-up-section)');
      await expect(archiveSection).toBeVisible();
      await archiveSection.locator('.watchlist-archive-toggle-btn').click();
      await expect(archiveSection.locator('.watchlist-card-wrapper[data-show-id="1396"]')).toBeVisible();

      // Filter pills: "In Progress", "Unstarted", and "Completed" work accurately
      await appPage.locator('.watchlist-filter-pill', { hasText: 'In Progress' }).click();
      await expect(appPage.locator('.watchlist-active-section .watchlist-card-wrapper[data-show-id="113962"]')).toBeVisible();
      await expect(appPage.locator('.watchlist-active-section .watchlist-card-wrapper[data-show-id="20101"]')).toHaveCount(0);

      await appPage.locator('.watchlist-filter-pill', { hasText: 'Unstarted' }).click();
      await expect(appPage.locator('.watchlist-active-section .watchlist-card-wrapper[data-show-id="20101"]')).toBeVisible();
      await expect(appPage.locator('.watchlist-active-section .watchlist-card-wrapper[data-show-id="113962"]')).toHaveCount(0);

      // 3. Verify Show Detail alignment for every tricky show
      await appPage.goto('/#show/114922');
      const citadelDetail = appPage.locator('.show-detail-container[data-show-id="114922"]');
      await expect(citadelDetail.locator('.hero-caught-up-badge')).toBeVisible();
      await expect(citadelDetail.locator('.uk-air-date-disclaimer')).toHaveCount(0);
      await expect(citadelDetail.locator('.next-episode-countdown')).toHaveCount(0);
      await appPage.goto('/#show/226637');
      const hpDetail = appPage.locator('.show-detail-container[data-show-id="226637"]');
      await expect(hpDetail.locator('.hero-caught-up-badge')).toBeVisible();
      await expect(hpDetail.locator('.next-episode-countdown')).toContainText('Garage Band');
      await expect(hpDetail.locator('.next-episode-provider')).toContainText('Disney+ UK');
      await expect(hpDetail.locator('.uk-air-date-disclaimer')).toHaveCount(0);

      await appPage.goto('/#show/114461');
      const ahsokaDetail = appPage.locator('.show-detail-container[data-show-id="114461"]');
      await expect(ahsokaDetail.locator('.hero-caught-up-badge')).toBeVisible();
      await expect(ahsokaDetail.locator('.next-episode-countdown')).toContainText('Episode 1');
      await expect(ahsokaDetail.locator('.next-episode-provider')).toContainText('Disney+ UK');
      await expect(ahsokaDetail.locator('.uk-air-date-disclaimer')).toHaveCount(0);

      await appPage.goto('/#show/84773');
      const ropDetail = appPage.locator('.show-detail-container[data-show-id="84773"]');
      await expect(ropDetail).toBeVisible();
      await expect(ropDetail.locator('.hero-caught-up-badge')).toHaveCount(0);
      await expect(ropDetail.locator('.next-episode-countdown')).toContainText('S3:E5');
      await expect(ropDetail.locator('.next-episode-provider')).toContainText('Prime Video UK');

      await appPage.goto('/#show/113962');
      const lionessDetail = appPage.locator('.show-detail-container[data-show-id="113962"]');
      await expect(lionessDetail).toBeVisible();
      await expect(lionessDetail.locator('.hero-caught-up-badge')).toHaveCount(0);
      await expect(lionessDetail.locator('.uk-air-date-disclaimer')).toHaveCount(0);
      await expect(lionessDetail.locator('.episode-card[data-season="3"][data-episode="1"] .episode-air-date')).toContainText('2026-08-02');

      // Watch toggle on Lioness S3E1 updates detail to Caught Up and moves card out of Home Up Next
      await lionessDetail.locator('.episode-card[data-season="3"][data-episode="1"] .episode-watch-toggle').click();
      await expect(lionessDetail.locator('.episode-card[data-season="3"][data-episode="1"] .episode-watch-toggle')).toHaveClass(/watched/);
      await appPage.goto('/#home');
      await expect(appPage.locator('#up-next-row .scroll-card-wrapper[data-show-id="113962"]')).toHaveCount(0);

      await appPage.goto('/#show/12786');
      const murdochDetail = appPage.locator('.show-detail-container[data-show-id="12786"]');
      await expect(murdochDetail.locator('.hero-caught-up-badge')).toBeVisible();
      await expect(murdochDetail.locator('.uk-air-date-disclaimer')).toBeVisible();
      await expect(murdochDetail.locator('.next-episode-countdown')).toHaveCount(0);

      await appPage.goto('/#show/81723');
      const gildedDetail = appPage.locator('.show-detail-container[data-show-id="81723"]');
      await expect(gildedDetail.locator('.hero-caught-up-badge')).toBeVisible();
      await expect(gildedDetail.locator('.uk-air-date-disclaimer')).toBeVisible();
      await expect(gildedDetail.locator('.next-episode-countdown')).toHaveCount(0);

      await appPage.goto('/#show/244978');
      const rtpDetail = appPage.locator('.show-detail-container[data-show-id="244978"]');
      await expect(rtpDetail).toBeVisible();
      await expect(rtpDetail.locator('.hero-caught-up-badge')).toHaveCount(0);
      await expect(rtpDetail.locator('.uk-air-date-disclaimer')).toHaveCount(0);

      await appPage.goto('/#show/245703');
      const deptQDetail = appPage.locator('.show-detail-container[data-show-id="245703"]');
      await expect(deptQDetail.locator('.hero-caught-up-badge')).toBeVisible();
      await expect(deptQDetail.locator('.uk-air-date-disclaimer')).toHaveCount(0);
    } finally {
      executeSql(`INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('now_tv', 1);`);
      cleanCatalog();
    }
  });
});

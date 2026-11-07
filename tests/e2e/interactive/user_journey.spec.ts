import { execFileSync } from 'node:child_process';
import * as os from 'node:os';
import * as path from 'node:path';
import { test, expect } from '../fixtures/app';

const E2E_DB_PATH = path.join(os.tmpdir(), 'tellywatch-e2e', 'tellywatch-test.db');

function executeSql(sql: string) {
  execFileSync('sqlite3', [E2E_DB_PATH, sql], { stdio: 'pipe' });
}

function cleanCatalog() {
  executeSql(`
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
    INSERT INTO shows (id, title, release_year, overview, provider_ids, episodes_status, popularity)
    VALUES
    ('slow-horses', 'Slow Horses', 2022, 'British espionage drama series.', '["apple-tv-plus"]', 2, 95.0),
    ('broadchurch', 'Broadchurch', 2013, 'British crime drama television series.', '["itvx"]', 2, 85.0);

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

    // Clean up: toggle Netflix UK back off so subsequent tests start with default subscription state
    await netflixSwitchAfterReload.click();
    await expect(netflixSwitchAfterReload).not.toHaveClass(/active/);
    await appPage.waitForResponse((resp) => resp.url().includes('/api/v1/config/subscriptions') && resp.status() === 200);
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

      // In-progress show ("Slow Horses") appears first, displaying S2 E1 Next
      const firstCard = cards.nth(0);
      await expect(firstCard).toHaveAttribute('data-show-id', 'slow-horses');
      await expect(firstCard.locator('.card-up-next-badge')).toContainText('S2 E1 Next');

      // Unstarted show ("Broadchurch") appears second, displaying S1 E1 Next
      const secondCard = cards.nth(1);
      await expect(secondCard).toHaveAttribute('data-show-id', 'broadchurch');
      await expect(secondCard.locator('.card-up-next-badge')).toContainText('S1 E1 Next');
    } finally {
      cleanCatalog();
    }
  });

  test('GIVEN a show on the watchlist WHEN the user clicks "Reset Progress" THEN all episodes return to unwatched and the card updates immediately', async ({ appPage }) => {
    seedCatalog();
    seedWatchlist(['slow-horses']);
    seedWatchHistory('slow-horses', 1, [1, 2, 3, 4, 5, 6]);

    try {
      await appPage.goto('/#watchlist');
      await expect(appPage.locator('.watchlist-container')).toBeVisible();

      const card = appPage.locator('.watchlist-card-wrapper[data-show-id="slow-horses"]');
      await expect(card).toBeVisible();
      await expect(card.locator('.card-up-next-badge')).toContainText('S2 E1 Next');

      // Click Reset Progress
      const resetBtn = card.locator('.watchlist-reset-btn.btn-reset-progress');
      await expect(resetBtn).toBeVisible();
      await resetBtn.click();

      // Card updates immediately: progress resets and up next returns to S1 E1
      await expect(card.locator('.card-up-next-badge')).toContainText('S1 E1 Next');
      await expect(card.locator('.card-progress-bar')).toHaveCount(0);
      await expect(card.locator('.watchlist-season-btn', { hasText: 'Mark S1 Watched' })).toBeVisible();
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

      // Card renders with initial unstarted state -> S1 E1 Next and Mark S1 Watched button
      const card = appPage.locator('.watchlist-card-wrapper[data-show-id="slow-horses"]');
      await expect(card).toBeVisible();
      await expect(card.locator('.card-up-next-badge')).toContainText('S1 E1 Next');

      // 5. Mark Season 1 watched
      const markSeason1Btn = card.locator('.watchlist-season-btn', { hasText: 'Mark S1 Watched' });
      await expect(markSeason1Btn).toBeVisible();
      await markSeason1Btn.click();

      // 6. THEN card updates to display "S2 E1 Next" with updated progress bar (50%)
      await expect(card.locator('.card-up-next-badge')).toContainText('S2 E1 Next');
      const progressFill = card.locator('.card-progress-bar-fill');
      await expect(progressFill).toHaveAttribute('style', /width:\s*50(\.0+)?%/);

      // 7. Navigate back to show detail page and verify episode watch toggle on season accordion
      await appPage.goto('/#show/slow-horses');
      await expect(appPage.locator('.show-detail-container')).toBeVisible();

      const season2Accordion = appPage.locator('.season-accordion-item[data-season-number="2"]');
      await expect(season2Accordion).toBeVisible();
      // Expand Season 2 accordion
      const season2Header = season2Accordion.locator('.season-accordion-header');
      await season2Header.click();

      const s2ep1Row = season2Accordion.locator('.episode-row[data-episode-number="1"]');
      await expect(s2ep1Row).toBeVisible();
      const s2ep1Toggle = s2ep1Row.locator('.episode-watch-toggle');
      await expect(s2ep1Toggle).toBeVisible();
      await s2ep1Toggle.click();
      await expect(s2ep1Toggle).toHaveClass(/watched/);

      // 8. Return to Watchlist view to verify the closed user loop (RE-79, RE-81)
      const returnWatchlistTab = appPage.locator('a.nav-tab[href="#watchlist"]');
      await returnWatchlistTab.click();
      await expect(appPage).toHaveURL(/.*#\/?watchlist/);
      await expect(appPage.locator('.watchlist-container')).toBeVisible();

      // Verify PureShowCard displays updated progress (7 of 12 episodes = 58%) and up-next episode (S2 E2 Next)
      const watchlistCard = appPage.locator('.watchlist-card-wrapper[data-show-id="slow-horses"]');
      await expect(watchlistCard).toBeVisible();
      await expect(watchlistCard.locator('.card-up-next-badge')).toContainText('S2 E2 Next');
      const updatedProgressFill = watchlistCard.locator('.card-progress-bar-fill');
      await expect(updatedProgressFill).toHaveAttribute('style', /width:\s*58(\.3+)?%/);
    } finally {
      cleanCatalog();
    }
  });

  test('GIVEN an unhydrated show viewed on #/shows/:id WHEN priority hydration finishes THEN the page SHALL reactively display BBFC badge, providers, and season accordions', async ({ appPage }) => {
    cleanCatalog();
    executeSql(`
      INSERT INTO shows (id, title, release_year, overview, provider_ids, episodes_status, popularity)
      VALUES
      ('unhydrated-show', 'Unhydrated Show', 2024, 'Show awaiting deep metadata hydration.', '[]', 0, 75.0);
    `);

    try {
      await appPage.goto('/#show/unhydrated-show');
      await expect(appPage.locator('.show-detail-container')).toBeVisible();
      await expect(appPage.locator('.hero-title')).toContainText('Unhydrated Show');

      // Initially unhydrated: BBFC badge is unrated, no providers, empty season accordion
      await expect(appPage.locator('.bbfc-unrated')).toBeVisible();
      await expect(appPage.locator('.provider-launch-btn')).toHaveCount(0);
      await expect(appPage.locator('.season-accordion-item')).toHaveCount(0);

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
      await expect(appPage.locator('.season-accordion-item[data-season-number="1"]')).toBeVisible();
      await expect(appPage.locator('.season-name')).toContainText('Season 1');
      await expect(appPage.locator('.season-episode-count-badge')).toContainText('4 Episodes');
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

  test('GIVEN the application header, WHEN an automated user hovers over the ambient status dot, THEN the telemetry card displays valid completion metrics for Catalog Data and Poster Cache', async ({ appPage }) => {
    // Locate the ambient dot indicator in the header
    const ambientDot = appPage.locator('.ambient-dot-indicator');
    await expect(ambientDot).toBeVisible();

    // Verify initial ambient dot is attached
    await expect(ambientDot.locator('.status-dot.ambient-status-dot')).toBeAttached();

    // Before hover, the telemetry card should not be visible
    const telemetryCard = appPage.locator('.telemetry-card#lane-telemetry');
    await expect(telemetryCard).toBeHidden();

    // Event: Hover over the ambient telemetry indicator
    await ambientDot.hover();

    // Observable Outcome: Telemetry card opens and displays rich completion metrics
    await expect(telemetryCard).toBeVisible();
    const lanes = telemetryCard.locator('.telemetry-lane');
    await expect(lanes).toHaveCount(2);

    // Verify both pipelines by name and that percentage and pending counts are present
    const laneNames = telemetryCard.locator('.telemetry-lane-name');
    await expect(laneNames.nth(0)).toHaveText('Catalog Data');
    await expect(laneNames.nth(1)).toHaveText('Poster Cache');

    const lanePercents = telemetryCard.locator('.telemetry-lane-percent');
    await expect(lanePercents).toHaveCount(2);
    for (let i = 0; i < 2; i++) {
      await expect(lanePercents.nth(i)).toHaveText(/\d+(\.\d+)?%/);
    }

    const lanePending = telemetryCard.locator('.telemetry-lane-pending');
    await expect(lanePending).toHaveCount(2);
    for (let i = 0; i < 2; i++) {
      await expect(lanePending.nth(i)).toHaveText(/\d+ pending/);
    }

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

      // Verify back navigation returns to catalog cleanly
      const backLink = appPage.locator('.detail-back-link');
      await expect(backLink).toBeVisible();
      await backLink.click();
      await expect(appPage).toHaveURL(/.*#\/?discover/);
    } finally {
      cleanCatalog();
    }
  });

  test('GIVEN a show with upcoming next_episode_to_air and in-progress season WHEN viewing show detail THEN in-progress season is expanded by default, collapses and re-expands on header click, episode completion flips season badge to Caught Up, and hero displays countdown', async ({ appPage }) => {
    cleanCatalog();
    executeSql(`
      INSERT INTO shows (id, title, release_year, overview, provider_ids, episodes_status, popularity)
      VALUES
      ('slow-horses', 'Slow Horses', 2022, 'British espionage drama series.', '["apple-tv-plus"]', 2, 95.0);

      INSERT INTO show_details (show_id, tagline, backdrop_url, bbfc_rating, genres, episode_run_time, status, next_episode_to_air)
      VALUES
      ('slow-horses', 'Misfit spies saving Britain.', 'https://image.tmdb.org/t/p/w1280/backdrop.jpg', '15', '["Drama", "Thriller"]', 45, 'Returning Series',
       '{"season_number": 2, "episode_number": 3, "name": "Penny for Your Thoughts", "air_date": "2026-11-20"}');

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
      await expect(countdown).toContainText('Airs Fri, 20 Nov (2026-11-20)');
      await expect(countdown).toHaveCSS('display', 'flex');
      await expect(countdown.locator('.next-episode-tag')).toHaveCSS('text-transform', 'uppercase');
      await expect(countdown.locator('.next-episode-badge')).toBeVisible();
      await expect(countdown.locator('.next-episode-title')).toBeVisible();
      await expect(countdown.locator('.next-episode-air-date')).toBeVisible();

      // (a) In-progress season (Season 2) renders aria-expanded=true by default
      const s2Accordion = detailContainer.locator('.season-accordion-item[data-season-number="2"]');
      const s1Accordion = detailContainer.locator('.season-accordion-item[data-season-number="1"]');
      await expect(s2Accordion).toBeVisible();
      await expect(s1Accordion).toBeVisible();

      const s2TitleBtn = s2Accordion.locator('.season-header-title-btn');
      const s1TitleBtn = s1Accordion.locator('.season-header-title-btn');
      await expect(s2TitleBtn).toHaveAttribute('aria-expanded', 'true');
      await expect(s1TitleBtn).toHaveAttribute('aria-expanded', 'false');

      // Collapses on header click
      await s2TitleBtn.click();
      await expect(s2TitleBtn).toHaveAttribute('aria-expanded', 'false');

      // Re-expands on second header click
      await s2TitleBtn.click();
      await expect(s2TitleBtn).toHaveAttribute('aria-expanded', 'true');

      // (b) Episode toggle completing aired episodes flips season badge to Caught Up
      const s2Ep2Row = s2Accordion.locator('.episode-row[data-episode-number="2"]');
      await expect(s2Ep2Row).toBeVisible();
      const s2Ep2Toggle = s2Ep2Row.locator('.episode-watch-toggle');
      await s2Ep2Toggle.click();
      await expect(s2Ep2Toggle).toHaveClass(/watched/);

      // Status badge in Season 2 header flips to Caught Up
      const s2Badge = s2Accordion.locator('.season-status-badge.badge-caught-up');
      await expect(s2Badge).toBeVisible();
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

      const markWatchedBtn = s2Accordion.locator('.season-mark-watched-btn');
      await expect(markWatchedBtn).toBeVisible();
      await markWatchedBtn.click();

      // After clicking "Mark Season Watched", Season 2 and HeroBanner both display Caught Up
      await expect(s2Badge).toBeVisible();
      await expect(s2Badge).toContainText('Caught Up');
      await expect(heroCaughtUp).toBeVisible();
      await expect(heroCaughtUp).toContainText('Caught Up');
    } finally {
      cleanCatalog();
    }
  });
});

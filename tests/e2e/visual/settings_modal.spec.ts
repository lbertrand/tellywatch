import { test, expect } from '../fixtures/app';
import { DESKTOP_VIEWPORT, SNAPSHOT_OPTIONS } from './snapshot-options';

test.use({ viewport: DESKTOP_VIEWPORT });

test.describe('visual regression: settings modal (desktop 1280x720)', () => {
  test('settings modal renders without clipping and matches baseline', async ({ appPage }) => {
    await appPage.locator('.settings-gear-btn').click();

    const card = appPage.locator('.settings-card');
    await expect(appPage.locator('.settings-overlay')).toBeVisible();
    await expect(card).toBeVisible();
    await expect(appPage.locator('.provider-toggle-grid').first()).toBeVisible();

    // Clipping check: card fits inside viewport and no provider toggle overflows horizontally.
    const cardBox = (await card.boundingBox())!;
    expect(cardBox.x).toBeGreaterThanOrEqual(0);
    expect(cardBox.x + cardBox.width).toBeLessThanOrEqual(DESKTOP_VIEWPORT.width);
    expect(cardBox.y + cardBox.height).toBeLessThanOrEqual(DESKTOP_VIEWPORT.height);
    const horizontallyClipped = await card.evaluate(
      (cardElement) => cardElement.scrollWidth > cardElement.clientWidth,
    );
    expect(horizontallyClipped).toBe(false);

    // Catalog status shows sync timestamps/state that depend on network access: mask it.
    await expect(card).toHaveScreenshot('settings-modal-desktop.png', {
      ...SNAPSHOT_OPTIONS,
      mask: [appPage.locator('.catalog-status-card')],
    });

    // Provider grid sits below the fold of the scrollable card: assert no text/button clipping.
    const grid = appPage.locator('.provider-grid-wrapper');
    await grid.scrollIntoViewIfNeeded();
    const clippedToggles = await appPage
      .locator('.provider-toggle-grid > *')
      .evaluateAll(
        (toggleElements) =>
          toggleElements.filter((toggle) => toggle.scrollWidth > toggle.clientWidth).length,
      );
    expect(clippedToggles).toBe(0);
    await expect(grid).toHaveScreenshot('settings-provider-grid-desktop.png', SNAPSHOT_OPTIONS);
  });
});

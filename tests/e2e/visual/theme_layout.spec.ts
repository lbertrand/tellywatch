import { test, expect } from '../fixtures/app';
import { DESKTOP_VIEWPORT, SNAPSHOT_OPTIONS, volatileRegions } from './snapshot-options';

test.use({ viewport: DESKTOP_VIEWPORT });

test.describe('visual regression: midnight theme layout (desktop 1280x720)', () => {
  test('dashboard layout matches midnight theme baseline', async ({ appPage }) => {
    await expect(appPage).toHaveScreenshot('dashboard-desktop.png', {
      ...SNAPSHOT_OPTIONS,
      fullPage: true,
      mask: volatileRegions(appPage),
    });
  });

  test('header navigation aligns horizontally without wrapping', async ({ appPage }) => {
    const header = appPage.locator('.midnight-header');
    await expect(header).toBeVisible();

    const brand = await appPage.locator('.brand-container').boundingBox();
    const search = await appPage.locator('.search-container').boundingBox();
    const gear = await appPage.locator('.settings-gear-btn').boundingBox();
    const nav = await appPage.locator('.nav-tabs').boundingBox();
    expect(brand && search && gear && nav).toBeTruthy();

    const centers = [brand!, nav!, search!, gear!].map((b) => b.y + b.height / 2);
    const headerBox = (await header.boundingBox())!;
    for (const c of centers) {
      expect(Math.abs(c - centers[0])).toBeLessThanOrEqual(headerBox.height / 2);
    }
    // Left-to-right ordering: brand, search, then gear action.
    expect(brand!.x).toBeLessThan(search!.x);
    expect(search!.x).toBeLessThan(gear!.x);

    await expect(header).toHaveScreenshot('header-desktop.png', {
      ...SNAPSHOT_OPTIONS,
      mask: volatileRegions(appPage),
    });
  });
});

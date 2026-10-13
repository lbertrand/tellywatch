import { test, expect } from '../fixtures/app';
import { DESKTOP_VIEWPORT, SNAPSHOT_OPTIONS, volatileRegions } from './snapshot-options';

test.use({ viewport: DESKTOP_VIEWPORT });

const VERTICAL_CENTER_TOLERANCE_PX = 8;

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

    const headerBox = (await header.boundingBox())!;
    const childBoxes = [brand!, nav!, search!, gear!];
    // Single row: every child must start above the bottom edge of the shortest child.
    const firstRowBottom = Math.min(...childBoxes.map((box) => box.y + box.height));
    for (const box of childBoxes) {
      expect(box.y).toBeLessThan(firstRowBottom);
    }
    // Vertical centers stay within a small fixed pixel tolerance of the brand center.
    const brandCenter = brand!.y + brand!.height / 2;
    for (const box of childBoxes) {
      const verticalCenter = box.y + box.height / 2;
      expect(Math.abs(verticalCenter - brandCenter)).toBeLessThanOrEqual(VERTICAL_CENTER_TOLERANCE_PX);
    }
    // A wrapped second row would make the header at least twice as tall as its tallest child.
    const tallestChildHeight = Math.max(...childBoxes.map((box) => box.height));
    expect(headerBox.height).toBeLessThan(tallestChildHeight * 2);
    // Left-to-right ordering: brand, search, then gear action.
    expect(brand!.x).toBeLessThan(search!.x);
    expect(search!.x).toBeLessThan(gear!.x);

    await expect(header).toHaveScreenshot('header-desktop.png', {
      ...SNAPSHOT_OPTIONS,
      mask: volatileRegions(appPage),
    });
  });
});

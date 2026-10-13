import type { Locator, Page, PageAssertionsToHaveScreenshotOptions } from '@playwright/test';

interface ViewportConfig {
  width: number;
  height: number;
}

export const DESKTOP_VIEWPORT: ViewportConfig = { width: 1280, height: 720 };

export type SnapshotOptions = Pick<
  PageAssertionsToHaveScreenshotOptions,
  'maxDiffPixelRatio' | 'animations' | 'caret'
>;

/**
 * Mandated tolerance: diffs above 5% of pixels fail and Playwright emits expected/actual/diff images.
 * Single authoritative definition (deliberately not duplicated in playwright.config.ts).
 */
export const SNAPSHOT_OPTIONS: SnapshotOptions = {
  maxDiffPixelRatio: 0.05,
  animations: 'disabled',
  caret: 'hide',
};

/** Regions whose content is time- or backend-state-dependent and must not influence diffs. */
export function volatileRegions(page: Page): Locator[] {
  return [page.locator('.header-status-pill'), page.locator('.midnight-footer')];
}

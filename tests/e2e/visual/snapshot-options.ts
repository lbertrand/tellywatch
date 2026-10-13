import type { Locator, Page } from '@playwright/test';

export interface ViewportConfig {
  width: number;
  height: number;
}

export const DESKTOP_VIEWPORT: ViewportConfig = { width: 1280, height: 720 };

/** Mandated tolerance: diffs above 5% of pixels fail and Playwright emits expected/actual/diff images. */
export const SNAPSHOT_OPTIONS = {
  maxDiffPixelRatio: 0.05,
  animations: 'disabled' as const,
  caret: 'hide' as const,
};

/** Regions whose content is time- or backend-state-dependent and must not influence diffs. */
export function volatileRegions(page: Page): Locator[] {
  return [page.locator('.header-status-pill'), page.locator('.midnight-footer')];
}

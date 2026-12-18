import { test, expect } from '@playwright/test';

/**
 * Mobile viewport regression tests for the campaign grid layout.
 *
 * Verifies that campaign cards do not overflow or cause horizontal scroll
 * on narrow iOS viewports (iPhone SE: 375×667, iPhone 5: 320×568).
 *
 * Related issue: #1516 — mobile viewport breaks campaign grid layout on iOS 16.
 */

const MOBILE_VIEWPORTS = [
  { name: 'iPhone SE (375px)', width: 375, height: 667 },
  { name: 'iPhone 5 (320px)', width: 320, height: 568 },
];

for (const viewport of MOBILE_VIEWPORTS) {
  test.describe(`Campaign grid — ${viewport.name}`, () => {
    test.use({ viewport: { width: viewport.width, height: viewport.height } });

    test.beforeEach(async ({ page }) => {
      await page.addInitScript(() => {
        window.localStorage.setItem('trivela:tour_completed', 'true');
      });
    });

    test('campaign grid does not overflow the viewport width', async ({ page }) => {
      await page.goto('/');

      const grid = page.locator('.campaigns-grid').first();
      await grid.waitFor({ state: 'visible' }).catch(() => null);

      const bodyWidth = await page.evaluate(() => document.body.scrollWidth);
      expect(bodyWidth).toBeLessThanOrEqual(viewport.width);
    });

    test('page has no horizontal scrollbar', async ({ page }) => {
      await page.goto('/');

      const hasHorizontalScroll = await page.evaluate(
        () => document.documentElement.scrollWidth > document.documentElement.clientWidth
      );
      expect(hasHorizontalScroll).toBe(false);
    });

    test('campaign cards fit within the viewport without clipping', async ({ page }) => {
      await page.goto('/');

      const cards = page.locator('.campaign-card');
      const count = await cards.count();
      if (count === 0) return; // no cards rendered — skip

      for (let i = 0; i < Math.min(count, 3); i++) {
        const box = await cards.nth(i).boundingBox();
        if (!box) continue;
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(viewport.width + 1); // 1px rounding tolerance
      }
    });

    test('featured grid does not overflow on narrow viewport', async ({ page }) => {
      await page.goto('/');

      const featured = page.locator('.featured-grid').first();
      const exists = await featured.count();
      if (!exists) return;

      const box = await featured.boundingBox();
      if (!box) return;
      expect(box.width).toBeLessThanOrEqual(viewport.width);
    });
  });
}

import { startFakeBooru, type FakeBooru } from './fakeBooru';
import { expect, test } from './helpers';
import { PHONE, swipeNext } from './phoneFixtures';

test.use({ launchOptions: PHONE.launchOptions });

test.describe('phone detail, past the last loaded post', () => {
  test.use({ hasTouch: PHONE.hasTouch, isMobile: PHONE.isMobile, viewport: PHONE.viewport });

  for (const scrolled of [false, true]) {
    test(`"Loading more posts" is in the middle of the screen ${scrolled ? 'after the page is scrolled down' : 'at the top of the page'}`, async ({ page, allowConsoleError }) => {
      // The fake booru has no comments, so the core answers the comments request with a 502.
      allowConsoleError(/post-comments.*status of 502/);
      // A tall post, so the open post runs past the bottom of the screen.
      const posts = Array.from({ length: 200 }, (_, index) => ({ id: 200 - index, size: { width: 375, height: 1200 } }));
      let site: FakeBooru | undefined;
      // The first page goes through; every later page waits until the test releases it.
      let releaseNextPage: () => void = () => undefined;
      const nextPageHeld = new Promise<void>((resolve) => { releaseNextPage = resolve; });
      let requests = 0;
      await page.route('**/explore/posts?*', async (route) => {
        requests += 1;
        if (requests > 1) await nextPageHeld;
        await route.continue();
      });
      try {
        site = await startFakeBooru(page, 'fixture', posts);
        await page.goto('/app/explore');
        const cards = page.locator('[data-test-id="explore-card"]');
        await expect(cards.first()).toBeVisible();
        await cards.last().click();
        await expect(page.locator('.file-detail-panel-current')).toBeVisible();
        await swipeNext(page);
        const text = page.locator('.file-detail-loading-layer [role="status"]');
        await expect(text).toBeVisible();
        // A swipe resets the page to its top, so the reader scrolls only once the loading slot shows.
        // A wheel, as window.scrollTo is undone while the detail still holds the top of the page.
        if (scrolled) {
          await page.mouse.wheel(0, 200);
          await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
        }

        const box = await text.boundingBox();
        const viewport = page.viewportSize();
        if (!box || !viewport) throw new Error('The loading text has no box');
        const centre = box.y + box.height / 2;
        const middle = viewport.height / 2;
        const scrollY = await page.evaluate(() => window.scrollY);
        expect(box.y, `top of the text, page scrolled ${scrollY}px`).toBeGreaterThanOrEqual(0);
        expect(box.y + box.height, `bottom of the text, page scrolled ${scrollY}px`).toBeLessThanOrEqual(viewport.height);
        expect(Math.abs(centre - middle), `text centre at ${centre.toFixed(0)}px, screen middle at ${middle}px, page scrolled ${scrollY}px`).toBeLessThanOrEqual(40);
      } finally {
        releaseNextPage();
        await site?.close();
      }
    });
  }
});

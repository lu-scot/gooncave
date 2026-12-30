import { startFakeBooru } from './fakeBooru';
import { expect, test, type Page, waitForAnimations } from './helpers';

const POSTS = 60;
const HOUR_MS = 3_600_000;

/** Goes to Subscriptions in Settings and back without loading the app again, as a reader does. */
const visitSettings = async (page: Page, change: () => Promise<void>) => {
  // Only a phone hides the main menu behind a button.
  if (page.viewportSize()!.width < 768) await page.getByRole('button', { name: 'Open menu' }).click();
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('link', { name: /^Subscriptions Follow/ }).click();
  await change();
  await page.goBack();
  await expect(page.getByRole('heading', { name: 'Settings', exact: true })).toBeVisible();
  await page.goBack();
};

for (const [device, viewport] of [['a phone', { width: 375, height: 812 }], ['a desktop', { width: 1280, height: 800 }]] as const) {
  test(`on ${device}, removing and adding a subscription leaves the other posts where they are`, async ({ page }) => {
    await page.setViewportSize(viewport);
    const now = Date.now();
    const tags = ['fox', 'wolf', 'cat'];
    const site = await startFakeBooru(page, 'changes', Array.from({ length: POSTS }, (_, index) => ({
      id: POSTS - index,
      tagged: { tag: tags[index % 3], createdAt: new Date(now - (index + 1) * HOUR_MS).toISOString() }
    })));
    const wolves = Array.from({ length: POSTS }, (_, index) => index).filter((index) => index % 3 === 1).map((index) => `${site.siteId}:${POSTS - index}`);
    const feedPages: string[] = [];
    page.on('request', (request) => {
      const url = new URL(request.url());
      if (url.pathname.endsWith('/explore/subscriptions')) feedPages.push(url.search);
    });
    try {
      for (const artist of ['fox', 'wolf']) await page.request.post('/settings/subscriptions/artists', { data: { artist } });
      await page.goto('/app/explore?feed=subscribed');
      const cards = page.locator('[data-test-id="explore-card"]');
      await expect(cards).toHaveCount((POSTS / 3) * 2);
      const loaded = feedPages.length;
      await page.evaluate(() => window.scrollTo({ top: document.documentElement.scrollHeight * 0.6, behavior: 'instant' }));
      await page.mouse.move(viewport.width / 2, viewport.height / 2);
      // Up, so that a phone shows the bar with the menu again.
      await page.mouse.wheel(0, -150);
      if (viewport.width < 768) await expect(page.getByRole('button', { name: 'Open menu' })).toBeInViewport({ ratio: 1 });
      await waitForAnimations(page);
      /** The highest wolf post that starts on screen, and how far it has moved since. */
      const holdPlace = async () => {
        const kept = await page.locator('[data-detail-anchor]').evaluateAll((all, wolves) => all
          .map((card) => ({ id: card.getAttribute('data-detail-anchor')!, top: card.getBoundingClientRect().top }))
          .filter(({ id, top }) => top >= 0 && wolves.includes(id))
          .reduce((best, card) => (card.top < best.top ? card : best)).id, wolves);
        const anchor = page.locator(`[data-detail-anchor="${kept}"]`);
        const left = (await anchor.boundingBox())!.y;
        // The browser rounds scroll offsets to whole pixels.
        return async () => Math.abs((await anchor.boundingBox())!.y - left);
      };
      let moved = await holdPlace();

      await visitSettings(page, async () => {
        const group = page.getByRole('region', { name: 'Artists' });
        await group.getByRole('button', { name: 'Edit artists' }).click();
        await group.getByRole('button', { name: 'Unfollow fox' }).click();
        await expect(group.getByText('fox', { exact: true })).toHaveCount(0);
      });
      await expect(cards).toHaveCount(POSTS / 3);
      await expect.poll(moved, { message: 'the post the reader was at' }).toBeLessThanOrEqual(1);
      expect(feedPages.length, 'the feed is not loaded again').toBe(loaded);

      moved = await holdPlace();
      const before = await cards.evaluateAll((all) => all.map((card) => card.getAttribute('data-detail-anchor')));
      await visitSettings(page, async () => {
        await page.getByRole('combobox', { name: 'New search' }).fill('cat');
        await page.getByRole('button', { name: 'Subscribe', exact: true }).click();
        await expect(page.locator('.subscription-item').filter({ hasText: 'cat' })).toBeVisible();
      });
      // Every post from the newest wolf post to the last one shown, the cat posts at their dates.
      await expect.poll(() => cards.evaluateAll((all) => all.filter((card) => card.getAttribute('data-detail-anchor')).length))
        .toBeGreaterThan(before.length);
      // The columns decide the order of the tiles in the page, so only which posts show is compared.
      const number = (id: string | null) => Number(id!.split(':').at(-1));
      const shown = (await cards.evaluateAll((all) => all.map((card) => card.getAttribute('data-detail-anchor')))).map(number);
      const last = Math.min(...before.map(number));
      expect(shown.sort((a, b) => b - a), 'the wolf posts and the cat posts among them')
        .toEqual(Array.from({ length: POSTS }, (_, index) => POSTS - index).filter((id) => id % 3 !== 0 && id >= last));
      expect(feedPages.length, 'the feed is still not loaded again').toBe(loaded);
      await expect.poll(moved, { message: 'the same post after the second visit' }).toBeLessThanOrEqual(1);
    } finally {
      for (const artist of tags) await page.request.delete('/settings/subscriptions/artists', { data: { artist } });
      await page.request.put('/settings/subscriptions/tags', { data: { tags: [] } });
      await site.close();
    }
  });
}

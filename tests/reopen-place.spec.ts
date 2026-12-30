import { startFakeBooru } from './fakeBooru';
import { expect, test, uploadSampleImages, waitForPaint, type Page } from './helpers';

test.use({
  hasTouch: true,
  isMobile: true,
  viewport: { width: 390, height: 844 },
  userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148'
});

/** The phone puts the app in the background; resolves once the place is kept. */
const toBackground = async (page: Page) => {
  const kept = page.waitForResponse((response) => response.url().endsWith('/resume/place') && response.request().method() === 'PUT');
  await page.evaluate(() => {
    Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' });
    document.dispatchEvent(new Event('visibilitychange'));
  });
  expect((await kept).ok()).toBeTruthy();
};

/** The system closed the app, and the reader opens it again: it always starts at `/`. */
const startAgain = async (page: Page) => {
  await page.goto('/health');
  await page.goto('/');
};

/** The first tile whose top is on screen, and its height there. */
const topTile = (page: Page, card: string) =>
  page.evaluate((selector) => {
    const tiles = [...document.querySelectorAll<HTMLElement>(selector)]
      .map((tile) => ({
        id: tile.dataset.detailAnchor ?? tile.closest<HTMLElement>('[data-file-id]')?.dataset.fileId ?? '',
        top: tile.getBoundingClientRect().top
      }))
      .filter((tile) => tile.top >= 60)
      .sort((a, b) => a.top - b.top);
    return tiles[0];
  }, card);

const EXPLORE = '[data-test-id="explore-card"]';
const FILE = '[data-test-id="file-card"]';

const forgetPlace = (page: Page) => page.request.put('/resume/place', { data: 'null', headers: { 'content-type': 'application/json' } });

test('an app the phone closed reopens Explore on the same posts, place and open post', async ({ page, allowConsoleError }) => {
  // The fake booru has no comments to answer with.
  allowConsoleError(/\/explore\/post-comments/);
  const booru = await startFakeBooru(page, 'reopen', Array.from({ length: 200 }, (_, index) => ({ id: index + 1 })));
  try {
    await page.goto('/app/explore');
    const cards = page.locator(EXPLORE);
    await expect(cards.first()).toBeVisible();
    const firstPage = await cards.count();
    await page.getByRole('button', { name: 'Load more' }).click();
    await expect.poll(() => cards.count()).toBeGreaterThan(firstPage);
    await page.evaluate(() => window.scrollTo({ top: document.documentElement.scrollHeight / 2, behavior: 'instant' }));
    await waitForPaint(page);
    const loaded = await cards.count();
    const before = await topTile(page, EXPLORE);
    const list = page.waitForResponse((response) => response.url().endsWith('/resume/list') && response.request().method() === 'PUT');
    await toBackground(page);
    await list.catch(() => undefined);
    const asked = booru.pagesAsked.length;

    await startAgain(page);
    await expect(page).toHaveURL(/\/app\/explore/);
    await expect(cards).toHaveCount(loaded);
    await expect.poll(async () => Math.abs((await topTile(page, EXPLORE)).top - before.top)).toBeLessThan(3);
    expect((await topTile(page, EXPLORE)).id).toBe(before.id);
    // The posts come from the phone, not from the site.
    expect(booru.pagesAsked.length).toBe(asked);

    await page.locator(`[data-detail-anchor=${JSON.stringify(before.id)}]`).click();
    await expect(page.locator('.file-detail-panel-current')).toBeVisible();
    await toBackground(page);
    await startAgain(page);
    await expect(page.locator('.file-detail-panel-current')).toBeVisible();
    await expect(page).toHaveURL(/post=/);
    await page.goBack();
    await expect(page.locator('.file-detail-panel-current')).toHaveCount(0);
    await expect(page).toHaveURL(/\/app\/explore/);
    await expect.poll(async () => (await topTile(page, EXPLORE)).id).toBe(before.id);
  } finally {
    await forgetPlace(page);
    await booru.close();
  }
});

test('an app the phone closed reopens the Library far down, at the same file', async ({ page }) => {
  const names = Array.from({ length: 150 }, (_, index) => `reopen-${Date.now()}-${index}.png`);
  await uploadSampleImages(page, names);
  try {
    await page.goto('/app/gallery');
    const cards = page.locator(FILE);
    await expect(cards.first()).toBeVisible();
    // Past the first page of files, which loads the next.
    for (let round = 0; round < 3; round += 1) {
      await page.evaluate(() => window.scrollTo({ top: document.documentElement.scrollHeight, behavior: 'instant' }));
      await waitForPaint(page);
    }
    await page.evaluate(() => window.scrollBy({ top: -1500, behavior: 'instant' }));
    await waitForPaint(page);
    const depth = await page.evaluate(() => window.scrollY);
    expect(depth).toBeGreaterThan(3_000);
    const before = await topTile(page, FILE);
    expect(before.id).not.toBe('');
    await toBackground(page);

    await startAgain(page);
    await expect(page).toHaveURL(/\/app\/gallery/);
    await expect.poll(async () => (await topTile(page, FILE))?.id).toBe(before.id);
    await expect.poll(async () => Math.abs((await topTile(page, FILE)).top - before.top)).toBeLessThan(3);
  } finally {
    await forgetPlace(page);
    await page.goto('/health');
    const { files } = (await (await page.request.get('/files?limit=500')).json()) as { files: { id: string; path: string }[] };
    const mine = files.filter((file) => names.includes(file.path.split('/').pop() ?? ''));
    await Promise.all(mine.map((file) => page.request.delete(`/files/${file.id}`)));
  }
});

test.describe('on a desktop', () => {
  test.use({ hasTouch: false, isMobile: false, userAgent: 'Mozilla/5.0 (X11; Linux x86_64) Chrome/140.0' });

  test('the app starts on the Library', async ({ page }) => {
    await page.goto('/app/settings');
    await expect(page).toHaveURL(/\/app\/settings/);
    await page.evaluate(() => {
      Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' });
      document.dispatchEvent(new Event('visibilitychange'));
    });
    await startAgain(page);
    await expect(page).toHaveURL(/\/app\/gallery/);
  });
});

import type { ElectronApplication } from '@playwright/test';

// Shared with desktop/windows/install.spec.ts, which CI skips when only the interface changes: a
// button renamed there has to be renamed here for this folder's tests, and then both follow.

/** A picture or video of the Library. */
export const FILE_CARD = '[data-test-id="file-card"]';

/** Answers the questions of a first start and returns the window, on the Library. */
export async function enterLibrary(app: ElectronApplication) {
  const page = await app.firstWindow();
  await page.getByRole('button', { name: 'No thanks' }).click();
  await page.getByRole('button', { name: 'Explore GoonCave' }).click();
  return page;
}

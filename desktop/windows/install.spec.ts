import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

import { _electron as electron, expect, test, type ElectronApplication } from '@playwright/test';

const INSTALLER =
  process.env.GOONCAVE_INSTALLER ??
  path.resolve(__dirname, '..', '..', 'target', 'windows-installer', 'GoonCave-windows-x64.exe');
const LOCAL = process.env.LOCALAPPDATA ?? '';
const PROGRAM = path.join(LOCAL, 'Programs', 'gooncave');
const EXE = path.join(PROGRAM, 'GoonCave.exe');
const CORE = path.join(PROGRAM, 'resources', 'core');
const DATA = path.join(LOCAL, 'app.gooncave.desktop');
const LIBRARY = path.join(DATA, 'library');

const running = () =>
  execFileSync('tasklist', ['/fo', 'csv', '/nh'], { encoding: 'utf8' })
    .split('\n')
    .filter((line) => /^"(GoonCave|gooncave-desktop|ffmpeg|ffprobe)\.exe"/i.test(line));

const open = async () => {
  const app = await electron.launch({ executablePath: EXE });
  const page = await app.firstWindow();
  await expect(page).toHaveTitle(/GoonCave/);
  return { app, page };
};

/** Closes the window as a person does, and waits until nothing of the app runs. */
const close = async (app: ElectronApplication) => {
  const exited = new Promise((resolve) => app.process().once('exit', resolve));
  await (await app.firstWindow()).close();
  expect(await exited).toBe(0);
  await expect.poll(running).toEqual([]);
};

const expectLibrary = async (page: Awaited<ReturnType<typeof open>>['page']) => {
  const pictures = page.locator('[data-test-id="file-card"] img');
  await expect(pictures).toHaveCount(2, { timeout: 60_000 });
  await expect
    .poll(() => pictures.evaluateAll((all) => all.every((img) => (img as HTMLImageElement).naturalWidth > 0)))
    .toBe(true);
};

test('the package installs, opens the Library, updates in place and leaves the library when removed', async () => {
  // It uses the real install and data folders, so it must never run where someone uses the app.
  for (const folder of [PROGRAM, DATA]) {
    expect(fs.existsSync(folder), `${folder} exists: run this only on a computer without GoonCave`).toBe(false);
  }
  execFileSync(INSTALLER, ['/S']);
  expect(fs.existsSync(EXE)).toBe(true);
  // The runner has these libraries itself, a new computer does not.
  expect(fs.readdirSync(CORE)).toEqual(
    expect.arrayContaining(['msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll'])
  );

  // Names a person may have, and a video: its thumbnail needs both packaged programs.
  fs.mkdirSync(path.join(LIBRARY, 'Estate è qui'), { recursive: true });
  fs.copyFileSync(
    path.resolve(__dirname, '..', '..', 'frontend', 'public', 'apple-touch-icon.png'),
    path.join(LIBRARY, 'Estate è qui', '写真 1.png')
  );
  execFileSync(path.join(CORE, 'ffmpeg.exe'), [
    '-v', 'error', '-f', 'lavfi', '-i', 'testsrc=size=320x240:duration=1', path.join(LIBRARY, 'clip 1.mp4')
  ]);

  const first = await open();
  await first.page.getByRole('button', { name: 'No thanks' }).click();
  await first.page.getByRole('button', { name: 'Explore GoonCave' }).click();
  await expect(first.page.locator('.page-header')).toBeVisible();
  await expectLibrary(first.page);
  expect(fs.existsSync(path.join(DATA, 'window'))).toBe(true);
  await close(first.app);

  execFileSync(INSTALLER, ['/S', '--updated']);
  const second = await open();
  await expectLibrary(second.page);
  await close(second.app);

  execFileSync(path.join(PROGRAM, 'Uninstall GoonCave.exe'), ['/S']);
  // The uninstaller goes on in a copy of itself after this call returns.
  await expect.poll(() => fs.existsSync(EXE), { timeout: 60_000 }).toBe(false);
  expect(fs.readdirSync(LIBRARY).sort()).toEqual(['Estate è qui', 'clip 1.mp4']);
});

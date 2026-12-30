import { defineConfig } from '@playwright/test';

// Installs, uses and removes the Windows package: `bash desktop/windows/package.sh` first.
export default defineConfig({
  testDir: '.',
  testMatch: '*.spec.ts',
  timeout: 5 * 60_000,
  workers: 1
});

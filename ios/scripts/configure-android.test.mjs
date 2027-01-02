import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import process from 'node:process';
import { test } from 'node:test';

test('regeneration updates the verifier without duplicating it or silently losing the network policy', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'gooncave-android-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const cwd = join(root, 'ios');
  const app = join(cwd, 'src-tauri/gen/android/app');
  mkdirSync(join(app, 'src/main'), { recursive: true });
  const manifest = join(app, 'src/main/AndroidManifest.xml');
  const build = join(app, 'build.gradle.kts');
  writeFileSync(build, 'plugins {}\n');
  writeFileSync(manifest, '<application android:usesCleartextTraffic="${usesCleartextTraffic}"></application>');
  const configure = (version) => {
    writeFileSync(join(root, 'Cargo.lock'), `name = "rustls-platform-verifier-android"\nversion = "${version}"\n`);
    return spawnSync(process.execPath, [join(import.meta.dirname, 'configure-android.mjs')], { cwd });
  };
  assert.equal(configure('0.2.0').status, 0);
  assert.equal(configure('0.3.0').status, 0);
  assert.match(readFileSync(manifest, 'utf8'), /android:networkSecurityConfig=/);
  const generated = readFileSync(manifest, 'utf8');
  assert.equal(generated.match(/android\.permission\.POST_NOTIFICATIONS/g)?.length, 1);
  assert.equal(generated.match(/\.SyncJob/g)?.length, 1);
  assert.equal(generated.match(/\.ReceiveActivity/g)?.length, 1);
  // Without it a rotation restarts the activity mid-copy and offers the same import again.
  assert.match(generated, /\.ReceiveActivity"[^>]*android:configChanges="[^"]*orientation[^"]*screenSize/);
  assert.doesNotMatch(generated, /MANAGE_EXTERNAL_STORAGE|READ_MEDIA|READ_EXTERNAL_STORAGE/);
  const output = readFileSync(build, 'utf8');
  for (const host of ['127.0.0.1', 'tauri.localhost']) {
    assert.ok(output.includes(`<domain includeSubdomains="false">${host}</domain>`));
  }
  assert.deepEqual(output.match(/rustls-platform-verifier:[\d.]+/g), ['rustls-platform-verifier:0.3.0']);
  writeFileSync(manifest, '<application/>');
  assert.notEqual(configure('0.3.0').status, 0);
});

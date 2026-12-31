import { readFileSync } from 'node:fs';
import { URL, URLSearchParams } from 'node:url';
import { runInNewContext } from 'node:vm';
import { test } from 'node:test';
import assert from 'node:assert/strict';

const script = readFileSync(new URL('../ui/index.html', import.meta.url), 'utf8').match(/<script>([\s\S]*?)<\/script>/i)[1];

const readyScript = readFileSync(new URL('../src-tauri/src/opening-ready.js', import.meta.url), 'utf8');

function open(protocol, invoke, { ready = false, search = '?opening' } = {}) {
  const elements = {};
  const location = { protocol, search };
  const document = { getElementById: id => elements[id] ??= { addEventListener(_, fn) { this.click = fn; } } };
  const window = new EventTarget();
  window.__TAURI_INTERNALS__ = { invoke };
  const finish = () => runInNewContext(readyScript, { window, Event });
  if (ready) finish();
  let deadline;
  const setTimeout = callback => { deadline = callback; };
  const clearTimeout = () => { deadline = undefined; };
  runInNewContext(script, { document, location, URLSearchParams, window, setTimeout, clearTimeout });
  return { elements, finish, expire: () => deadline?.() };
}

test('only the Android opening page requests native navigation after loading', async () => {
  const calls = [];
  const invoke = command => { calls.push(command); };
  open('tauri:', invoke).finish();
  open('http:', invoke, { search: '?reason=full' }).finish();
  assert.deepEqual(calls, []);
  const { elements, finish, expire } = open('http:', invoke);
  assert.deepEqual(calls, []);
  finish();
  finish();
  expire();
  await Promise.resolve();
  assert.deepEqual(calls, ['retry']);
  assert.equal(elements.failed.hidden, true);
});

test('the first open is not lost when the native page callback comes first', () => {
  const calls = [];
  const { finish } = open('http:', command => { calls.push(command); }, { ready: true });
  assert.deepEqual(calls, ['retry']);
  finish();
  assert.deepEqual(calls, ['retry']);
});

test('a missing signal cannot strand the opening page or cause a second attempt', async () => {
  let attempts = 0;
  const { elements, finish, expire } = open('http:', () => {
    if (++attempts === 1) throw new Error('unavailable');
  });
  expire();
  assert.equal(elements.failed.hidden, false);
  assert.equal(elements.retry.disabled, false);
  await elements.retry.click();
  finish();
  assert.equal(attempts, 2);
});

test('Android startup errors show the reason and allow a retry', async () => {
  let attempts = 0;
  const { elements, finish } = open('http:', () => {
    if (++attempts === 1) throw new Error('disk full');
  });
  finish();
  finish();
  assert.equal(attempts, 1);
  assert.equal(elements.failed.hidden, false);
  assert.match(elements.detail.textContent, /disk full/);
  await elements.retry.click();
  assert.equal(attempts, 2);
});

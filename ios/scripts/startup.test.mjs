import { readFileSync } from 'node:fs';
import { URL, URLSearchParams } from 'node:url';
import { runInNewContext } from 'node:vm';
import { test } from 'node:test';
import assert from 'node:assert/strict';

const script = readFileSync(new URL('../ui/index.html', import.meta.url), 'utf8').match(/<script>([\s\S]*?)<\/script>/i)[1];

function open(protocol, invoke) {
  const elements = {};
  const location = { protocol, search: '?opening' };
  const document = { getElementById: id => elements[id] ??= { addEventListener(_, fn) { this.click = fn; } } };
  runInNewContext(script, { document, location, URLSearchParams, window: { __TAURI_INTERNALS__: { invoke } } });
  return { elements, location };
}

test('only the Android opening page requests native navigation after loading', async () => {
  const calls = [];
  const invoke = command => { calls.push(command); };
  open('tauri:', invoke);
  assert.deepEqual(calls, []);
  const { elements } = open('http:', invoke);
  await Promise.resolve();
  assert.deepEqual(calls, ['retry']);
  assert.equal(elements.failed.hidden, true);
});

test('Android startup errors show the reason and allow a retry', async () => {
  let attempts = 0;
  const { elements } = open('http:', () => {
    if (++attempts === 1) throw new Error('disk full');
  });
  assert.equal(elements.failed.hidden, false);
  assert.match(elements.detail.textContent, /disk full/);
  await elements.retry.click();
  assert.equal(attempts, 2);
});

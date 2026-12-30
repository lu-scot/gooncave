import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import test from 'node:test';
import worker from './worker.mjs';

const day = 86400000;
const migrate = (sql, name) => sql.exec(readFileSync(new URL(`migrations/${name}.sql`, import.meta.url), 'utf8'));

function setup(t) {
  const sql = new DatabaseSync(':memory:');
  t.after(() => sql.close());
  migrate(sql, '0001_initial');
  migrate(sql, '0002_first_this_week');
  const DB = {
    prepare: text => ({ bind: (...args) => ({ first: () => sql.prepare(text).get(...args), run: () => sql.prepare(text).run(...args) }) }),
    batch: statements => statements.forEach(s => s.run())
  };
  t.mock.timers.enable({ apis: ['Date'], now: Date.UTC(2026, 11, 25) });
  const send = async (id, group, extra) => (await worker.fetch(new Request('https://example.test/activity', {
    method: 'POST', headers: { 'content-type': 'application/json', 'content-length': '200' },
    body: JSON.stringify({ day: new Date().toISOString().slice(0, 10), installation: id.repeat(64),
      group: group?.repeat(64) ?? null, ...extra })
  }), { DB })).status;
  const rows = () => sql.prepare('SELECT * FROM daily ORDER BY day').all().map(row => Object.values(row));
  const cleanup = () => worker.scheduled({ scheduledTime: Date.now() }, { DB });
  return { sql, send, rows, cleanup };
}

test('daily counts survive retries, linking, invalid reports and repeated cleanup', async t => {
  const { sql, send, rows, cleanup } = setup(t);
  assert.equal(await send('a', 'b', { site: 'private' }), 400);
  assert.equal(await send('x', 'b'), 400);
  assert.equal(await send('a', 'b', { day: '2026-12-24' }), 400);
  assert.equal(await send('a'), 204);
  for (let i = 0; i < 3; i++) assert.equal(await send('a', 'b'), 204);
  await send('c', 'b');
  await send('d');
  const first = ['2026-12-25', 2, 3, 1, 1, null];
  assert.deepEqual(rows(), [first]);
  t.mock.timers.tick(day);
  assert.equal(await send('a', 'b'), 503);
  assert.deepEqual(rows(), [first]);
  for (let i = 0; i < 2; i++) await cleanup();
  assert.equal(await send('a', 'b'), 204);
  assert.deepEqual(rows(), [first, ['2026-12-26', 1, 1, 0, 0, null]]);
  assert.equal(sql.prepare('SELECT count(*) AS n FROM reports').get().n, 1);
});

test('the weekly flag is optional and strictly boolean', async t => {
  const { sql, send } = setup(t);
  for (const firstThisWeek of [1, 'true', null]) assert.equal(await send('a', 'b', { firstThisWeek }), 400);
  assert.equal(await send('a', 'b', { firstThisWeek: true, site: 'private' }), 400);
  assert.equal(sql.prepare('SELECT count(*) AS n FROM reports').get().n, 0);
  const stored = () => Object.values(sql.prepare('SELECT participant, first_this_week FROM reports').get());
  const writes = () => sql.prepare('SELECT total_changes() AS n').get().n;
  assert.equal(await send('a', 'b'), 204);
  assert.deepEqual(stored(), ['b'.repeat(64), null]);
  assert.equal(await send('a', 'b', { firstThisWeek: true }), 204);
  assert.deepEqual(stored(), ['b'.repeat(64), 1]);
  const before = writes();
  assert.equal(await send('a', 'b', { firstThisWeek: true }), 204);
  assert.equal(writes(), before);
  assert.equal(await send('a', 'c', { firstThisWeek: false }), 204);
  assert.deepEqual(stored(), ['c'.repeat(64), 0]);
});

test('weekly firsts count participants once and survive cleanup', async t => {
  const { rows, send, cleanup } = setup(t);
  const first = { firstThisWeek: true };
  const later = { firstThisWeek: false };
  await send('a', 'e', first);
  await send('b', 'e', first);
  await send('c', 'f', first);
  await send('d', 'f', later);
  await send('1', null, first);
  await send('2', null, later);
  const friday = ['2026-12-25', 4, 6, 2, 2, 3];
  assert.deepEqual(rows(), [friday]);
  t.mock.timers.tick(day);
  await cleanup();
  await send('a', 'e', later);
  assert.deepEqual(rows(), [friday, ['2026-12-26', 1, 1, 0, 0, 0]]);
});

test('a participant without the flag leaves the day without a weekly count', async t => {
  const { rows, send } = setup(t);
  await send('a', 'e', { firstThisWeek: true });
  await send('b', 'e');
  assert.deepEqual(rows(), [['2026-12-25', 1, 2, 1, 0, 1]]);
  await send('c');
  assert.deepEqual(rows(), [['2026-12-25', 2, 3, 1, 1, null]]);
});

test('weeks run from Monday to Sunday and show unique users only when measured', t => {
  const { sql } = setup(t);
  const add = sql.prepare('INSERT INTO totals VALUES(?, ?, ?, 0, 0, ?)');
  for (const [day, users, first] of [
    ['2026-12-13', 9, 9],
    ['2026-12-14', 4, 4], ['2026-12-20', 6, 3],
    ['2026-12-21', 4, 4], ['2026-12-22', 2, null],
    ['2026-12-28', 5, 5], ['2027-01-03', 3, 1],
    ['2027-01-04', 8, 2]
  ]) add.run(day, users, users, first);
  const weeks = sql.prepare('SELECT * FROM weekly ORDER BY monday').all().map(row => Object.values(row));
  assert.deepEqual(weeks, [
    ['2026-12-07', 1, 9, 9, 9, 9],
    ['2026-12-14', 2, 7, 5, 6, 10],
    ['2026-12-21', 2, null, 3, 4, 6],
    ['2026-12-28', 2, 6, 4, 5, 8],
    ['2027-01-04', 1, null, 8, 8, 8]
  ]);
});

test('0002 keeps existing rows and the previous Worker working', t => {
  const sql = new DatabaseSync(':memory:');
  t.after(() => sql.close());
  migrate(sql, '0001_initial');
  sql.exec(`INSERT INTO totals VALUES('2026-12-24', 4, 5, 1, 2);
    INSERT INTO reports VALUES('2026-12-25', 'a', 'b')`);
  migrate(sql, '0002_first_this_week');
  const rows = () => sql.prepare('SELECT * FROM daily ORDER BY day').all().map(row => Object.values(row));
  assert.deepEqual(rows(), [['2026-12-24', 4, 5, 1, 2, null], ['2026-12-25', 1, 1, 0, 0, null]]);
  // Statements of the Worker deployed before 0002.
  const insert = sql.prepare(`INSERT INTO reports(day,installation,participant) VALUES(?,?,?)
    ON CONFLICT(day,installation) DO UPDATE SET participant=excluded.participant
    WHERE participant IS NOT excluded.participant`);
  insert.run('2026-12-25', 'a', null);
  insert.run('2026-12-25', 'c', 'b');
  sql.prepare('INSERT OR IGNORE INTO totals SELECT * FROM daily WHERE day < ?').run('2026-12-26');
  sql.prepare('DELETE FROM reports WHERE day < ?').run('2026-12-26');
  assert.deepEqual(rows(), [['2026-12-24', 4, 5, 1, 2, null], ['2026-12-25', 2, 2, 0, 1, null]]);
});

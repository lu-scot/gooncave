import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import test from 'node:test';
import dashboard, { summarize } from './dashboard.mjs';
import { errorPage, page } from './dashboard-page.mjs';

const NOON = Date.UTC(2026, 11, 30, 12);
const row = (day, users, first = null, installations = users) =>
  ({ day, estimated_users: users, installations, first_this_week: first });
const run = (rows, { stale = [], now = NOON, days = 30 } = {}) => summarize(rows, stale, { now, days });
const week = (rows, options) => run(rows, options).weekly.at(-1);

test('ISO week 53 spans the new year and the next week starts on Monday', () => {
  const { weekly } = run([row('2026-12-30', 2), row('2027-01-01', 3), row('2027-01-04', 4)],
    { now: Date.UTC(2027, 0, 4, 12) });
  assert.deepEqual(weekly.slice(-2).map(({ week, start, end, partial, high }) => ({ week, start, end, partial, high })), [
    { week: '2026-W53', start: '2026-12-28', end: '2027-01-03', partial: false, high: 5 },
    { week: '2027-W01', start: '2027-01-04', end: '2027-01-10', partial: true, high: 4 }
  ]);
  assert.equal(run([], { now: Date.UTC(2027, 0, 3, 12) }).weekly.at(-1).partial, true);
  assert.equal(run([], { now: Date.UTC(2026, 0, 1) }).weekly.at(-1).week, '2026-W01');
});

test('days run from the Monday of the first requested week to today and missing ones stay null', () => {
  for (const [days, start, length] of [[30, '2026-11-30', 31], [90, '2026-09-28', 94], [365, '2025-12-29', 367]]) {
    const { daily, weekly } = run([], { days });
    assert.equal(daily[0].day, start);
    assert.equal(weekly[0].start, start);
    assert.equal(new Set(daily.map(({ day }) => day)).size, length);
    assert.equal(daily.length, length);
    assert.equal(daily.at(-1).day, '2026-12-30');
  }
  const { daily, today, lastClosed, empty } = run([row('2026-12-27', 5, null, 6), row('2026-12-30', 2)]);
  assert.deepEqual(daily.slice(-4), [
    { day: '2026-12-27', users: 5, installations: 6, partial: false },
    { day: '2026-12-28', users: null, installations: null, partial: false },
    { day: '2026-12-29', users: null, installations: null, partial: false },
    { day: '2026-12-30', users: 2, installations: 2, partial: true }
  ]);
  assert.deepEqual(today, { day: '2026-12-30', users: 2, installations: 2 });
  assert.deepEqual(lastClosed, { day: '2026-12-29', users: null, installations: null });
  assert.equal(empty, false);
});

test('no data gives nulls and never zeros', () => {
  const summary = run([]);
  assert.equal(summary.empty, true);
  assert.deepEqual(summary.today, { day: '2026-12-30', users: null, installations: null });
  assert.ok(summary.daily.every(({ users, installations }) => users === null && installations === null));
  for (const { daysWithData, average, low, high, unique } of summary.weekly) {
    assert.deepEqual({ daysWithData, average, low, high, unique },
      { daysWithData: 0, average: null, low: null, high: null, unique: null });
  }
});

test('the weekly average ignores today while the range includes it', () => {
  assert.deepEqual(week([row('2026-12-30', 7, 7)]), {
    week: '2026-W53', start: '2026-12-28', end: '2027-01-03', partial: true,
    daysWithData: 1, average: null, low: 7, high: 7, unique: 7
  });
  const { average, low, high, daysWithData } = week([row('2026-12-28', 4), row('2026-12-29', 5), row('2026-12-30', 9)]);
  assert.deepEqual({ average, low, high, daysWithData }, { average: 4.5, low: 9, high: 18, daysWithData: 3 });
});

test('a day found in both totals and reports keeps the row with more users', () => {
  const rows = [row('2026-12-29', 5, null, 8), row('2026-12-29', 2)];
  for (const input of [rows, rows.toReversed()]) {
    const { lastClosed, weekly } = run(input);
    assert.deepEqual(lastClosed, { day: '2026-12-29', users: 5, installations: 8 });
    assert.equal(weekly.at(-1).high, 5);
    assert.equal(weekly.at(-1).daysWithData, 1);
  }
});

test('weekly unique users need the signal from every day and a plausible sum', () => {
  assert.equal(week([row('2026-12-28', 4, 4), row('2026-12-29', 5, 2)]).unique, 6);
  assert.equal(week([row('2026-12-28', 4, 4), row('2026-12-29', 4, 0)]).unique, 4);
  assert.equal(week([row('2026-12-28', 4, 4), row('2026-12-29', 3)]).unique, null);
  assert.equal(week([row('2026-12-28', 4, 2), row('2026-12-29', 5, 1)]).unique, null);
});

test('yesterday is stale from 00:10 UTC and older days always', () => {
  const at = (minute, stale) => run([], { stale, now: Date.UTC(2026, 11, 30, 0, minute) }).stale;
  assert.deepEqual(at(9, ['2026-12-28', '2026-12-29']), ['2026-12-28']);
  assert.deepEqual(at(10, ['2026-12-28', '2026-12-29']), ['2026-12-28', '2026-12-29']);
});

function open(t, now = NOON) {
  t.mock.timers.enable({ apis: ['Date'], now });
  const sql = new DatabaseSync(':memory:');
  t.after(() => sql.close());
  const migrations = new URL('migrations/', import.meta.url);
  for (const file of readdirSync(migrations).sort()) sql.exec(readFileSync(new URL(file, migrations), 'utf8'));
  const queries = [];
  const DB = {
    prepare: text => ({ bind: (...args) => ({ all: () => ({ results: sql.prepare(text).all(...args) }) }) }),
    batch: async statements => {
      queries.push(statements.length);
      return statements.map(statement => statement.all());
    }
  };
  const report = (day, id, group, first) => sql.prepare(
    'INSERT INTO reports(day, installation, participant, first_this_week) VALUES(?,?,?,?)'
  ).run(day, id.repeat(64), group?.repeat(64) ?? null, first);
  const get = (path = '/', { env = { ACCESS_AUD: 'aud' }, ctx = { access: { aud: 'aud' } }, method = 'GET' } = {}) =>
    dashboard.fetch(new Request(`https://example.test${path}`, { method }), { DB, ...env }, ctx);
  return { sql, DB, queries, report, get };
}

const nonceOf = response => response.headers.get('content-security-policy').match(/'nonce-([^']+)'/)[1];
async function assertPage(response, summary, days = 30) {
  assert.equal(response.status, 200);
  const text = await response.text();
  assert.equal(text, page(summary, { days, nonce: nonceOf(response) }));
  return text;
}

test('a request that Access did not authenticate gets 403 before the database is touched', async t => {
  const { get, queries } = open(t);
  for (const options of [
    { ctx: {} },
    { ctx: { access: {} } },
    { ctx: { access: { aud: 'other' } } },
    { env: {} },
    { env: {}, ctx: { access: {} } },
    { env: { ACCESS_AUD: '' }, ctx: { access: { aud: '' } } }
  ]) {
    for (const path of ['/', '/missing']) {
      const response = await get(path, options);
      assert.equal(response.status, 403);
      assert.equal(await response.text(), '');
    }
  }
  assert.equal(queries.length, 0);
});

test('the page shows what the real schema returns, with closed headers', async t => {
  const { sql, get, queries, report } = open(t);
  sql.exec("INSERT INTO totals(day, estimated_users, installations, multiple_installations, unlinked, first_this_week) VALUES('2026-12-28', 3, 4, 1, 0, 3)");
  report('2026-12-30', 'a', 'b', 1);
  report('2026-12-30', 'c', 'b', 1);
  report('2026-12-30', 'd', null, 0);
  const rows = [row('2026-12-28', 3, 3, 4), row('2026-12-30', 2, 1, 3)];
  const response = await get();
  const text = await assertPage(response, run(rows));
  const [, monday, tuesday] = text.match(/<tbody.*?<\/tr>/s)[0].split('<td ');
  assert.match(monday, /28 Dec: <\/span>3<.*4<span class="sr"> installations/s);
  assert.match(tuesday, /29 Dec: <\/span><span>none</);
  assert.match(text, /<b>4<\/b> unique so far/);
  assert.doesNotMatch(text, /unique so far, not measured/);
  assert.deepEqual(queries, [2]);
  assert.deepEqual(Object.fromEntries(response.headers), {
    'cache-control': 'no-store',
    'content-security-policy': `default-src 'none'; style-src 'nonce-${nonceOf(response)}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
    'content-type': 'text/html; charset=utf-8',
    'referrer-policy': 'no-referrer',
    'x-content-type-options': 'nosniff'
  });
  assert.notEqual(nonceOf(await get()), nonceOf(response));
});

test('a week without the signal is shown as not measured and an empty database says so', async t => {
  const { sql, get } = open(t);
  const empty = await assertPage(await get(), run([]));
  assert.match(empty, /No reports recorded in this range/);
  assert.doesNotMatch(empty, /<table|role="alert"/);
  sql.exec("INSERT INTO totals(day, estimated_users, installations, multiple_installations, unlinked) VALUES('2026-12-28', 3, 4, 1, 0), ('2026-12-29', 5, 5, 0, 0)");
  const text = await assertPage(await get(), run([row('2026-12-28', 3, null, 4), row('2026-12-29', 5)]));
  assert.match(text, /4 a day on average<br>5 to 8 unique so far, not measured/);
});

test('the first week is complete and only the listed periods are accepted', async t => {
  const { sql, get } = open(t);
  // 2026-11-30 is the Monday before the first of the 30 days, 2026-12-01.
  sql.exec("INSERT INTO totals(day, estimated_users, installations, multiple_installations, unlinked) VALUES('2026-11-29', 9, 9, 0, 0), ('2026-11-30', 6, 6, 0, 0)");
  const fallback = run([row('2026-11-30', 6)]);
  for (const path of ['/', '/?days=30', '/?days=31', '/?days=', '/?days=x', '/?days=-90']) await assertPage(await get(path), fallback);
  const all = [row('2026-11-29', 9), row('2026-11-30', 6)];
  for (const days of [90, 365]) await assertPage(await get(`/?days=${days}`), run(all, { days }), days);
  assert.equal((await get('/other')).status, 404);
  assert.equal((await get('/', { method: 'POST' })).status, 404);
});

test('yesterday still in reports is counted once and warned about only after the cleanup time', async t => {
  const { get, report } = open(t, Date.UTC(2026, 11, 30, 0, 2));
  report('2026-12-29', 'a', 'b', 1);
  const expected = stale => run([row('2026-12-29', 1, 1)], { stale, now: Date.now() });
  const early = await assertPage(await get(), expected([]));
  assert.doesNotMatch(early, /role="alert"/);
  t.mock.timers.tick(8 * 60000);
  const late = await assertPage(await get(), expected(['2026-12-29']));
  assert.match(late, /role="alert".*Reports from 29 Dec still wait/s);
});

test('a database failure gives an error page and logs no data', async t => {
  const { DB, get } = open(t);
  const log = t.mock.method(console, 'error', () => {});
  DB.batch = async () => { throw new Error('secret detail'); };
  const response = await get();
  assert.equal(response.status, 503);
  assert.equal(await response.text(), errorPage({ nonce: nonceOf(response) }));
  assert.equal(response.headers.get('cache-control'), 'no-store');
  assert.match(response.headers.get('content-security-policy'), /^default-src 'none'/);
  assert.equal(log.mock.callCount(), 1);
  assert.doesNotMatch(String(log.mock.calls[0].arguments), /secret/);
});

import { errorPage, page } from './dashboard-page.mjs';

const DAY = 86400000;
// The cleanup cron of worker.mjs runs at 00:05 UTC.
const CLEANUP_DUE = 10 * 60000;
const PERIODS = [30, 90, 365];

const utcDay = time => new Date(time).toISOString().slice(0, 10);
const monday = time => time - (new Date(time).getUTCDay() + 6) % 7 * DAY;
const firstMonday = (today, days) => monday(today - (days - 1) * DAY);
const range = (from, to, step) => Array.from({ length: Math.floor((to - from) / step) + 1 }, (_, i) => from + i * step);

/** ISO week of a Monday: the year is the one that contains its Thursday. */
function isoWeek(start) {
  const thursday = start + 3 * DAY;
  const year = new Date(thursday).getUTCFullYear();
  const number = Math.floor((thursday - Date.UTC(year, 0, 1)) / (7 * DAY)) + 1;
  return `${year}-W${String(number).padStart(2, '0')}`;
}

function summarizeWeek(start, today, byDay) {
  const data = range(start, start + 6 * DAY, DAY).map(time => byDay.get(utcDay(time))).filter(Boolean);
  const sum = (rows, key) => rows.reduce((total, row) => total + row[key], 0);
  const closed = data.filter(row => row.day < utcDay(today));
  const low = data.length ? Math.max(...data.map(row => row.estimated_users)) : null;
  const flagged = data.length > 0 && data.every(row => row.first_this_week != null);
  const unique = flagged ? sum(data, 'first_this_week') : null;
  return {
    week: isoWeek(start),
    start: utcDay(start),
    end: utcDay(start + 6 * DAY),
    partial: start + 6 * DAY >= today,
    daysWithData: data.length,
    average: closed.length ? sum(closed, 'estimated_users') / closed.length : null,
    low,
    high: data.length ? sum(data, 'estimated_users') : null,
    // A sum below the busiest day misses first reports, for example after one library became two.
    unique: unique !== null && unique >= low ? unique : null
  };
}

/** `rows` come from the view `daily`, starting on the Monday of the first requested week; `now` is in milliseconds. */
export function summarize(rows, staleDays, { now, days }) {
  const today = Date.parse(utcDay(now));
  const byDay = new Map();
  for (const row of rows) {
    if (!(byDay.get(row.day)?.estimated_users >= row.estimated_users)) byDay.set(row.day, row);
  }
  const daily = range(firstMonday(today, days), today, DAY).map(time => {
    const day = utcDay(time);
    const row = byDay.get(day);
    return { day, users: row?.estimated_users ?? null, installations: row?.installations ?? null, partial: time === today };
  });
  const [lastClosed, current] = daily.slice(-2).map(({ day, users, installations }) => ({ day, users, installations }));
  const yesterday = utcDay(today - DAY);
  return {
    today: current,
    lastClosed,
    daily,
    weekly: range(firstMonday(today, days), today, 7 * DAY).map(start => summarizeWeek(start, today, byDay)),
    stale: staleDays.filter(day => day < yesterday || (day === yesterday && now - today >= CLEANUP_DUE)),
    empty: rows.length === 0
  };
}

const allowed = (env, ctx) =>
  typeof env.ACCESS_AUD === 'string' && env.ACCESS_AUD !== '' && ctx.access?.aud === env.ACCESS_AUD;

const html = (body, status, nonce) => new Response(body, {
  status,
  headers: {
    'Content-Type': 'text/html; charset=utf-8',
    'Cache-Control': 'no-store',
    'Content-Security-Policy': `default-src 'none'; style-src 'nonce-${nonce}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
    'X-Content-Type-Options': 'nosniff',
    'Referrer-Policy': 'no-referrer'
  }
});

export default {
  async fetch(request, env, ctx) {
    if (!allowed(env, ctx)) return new Response(null, { status: 403 });
    const url = new URL(request.url);
    if (request.method !== 'GET' || url.pathname !== '/') return new Response(null, { status: 404 });

    const days = PERIODS.find(period => String(period) === url.searchParams.get('days')) ?? PERIODS[0];
    const nonce = crypto.randomUUID();
    const now = Date.now();
    const today = Date.parse(utcDay(now));
    let results;
    try {
      results = await env.DB.batch([
        env.DB.prepare('SELECT day, estimated_users, installations, first_this_week FROM daily WHERE day >= ? ORDER BY day')
          .bind(utcDay(firstMonday(today, days))),
        env.DB.prepare('SELECT DISTINCT day FROM reports WHERE day < ? ORDER BY day').bind(utcDay(today))
      ]);
    } catch {
      console.error('Dashboard: reading the statistics database failed');
      return html(errorPage({ nonce }), 503, nonce);
    }
    const [daily, stale] = results.map(result => result.results);
    return html(page(summarize(daily, stale.map(row => row.day), { now, days }), { days, nonce }), 200, nonce);
  }
};

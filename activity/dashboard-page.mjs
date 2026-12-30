const RANGES = [30, 90, 365];
const BAR = 56;

const style = `
:root {
  color-scheme: light dark;
  --page: light-dark(#f4f4f4, #000);
  --panel: light-dark(#fff, #1c1c1c);
  --text: light-dark(#1a1a1a, #f5f5f5);
  --quiet: light-dark(#575757, #b3b3b3);
  --line: light-dark(#dedede, #3a3a3a);
  --accent: light-dark(#7d4e00, #ffc97f);
  --on-accent: light-dark(#fff, #482900);
}
* { box-sizing: border-box; }
body { margin: 0; background: var(--page); color: var(--text); font: 1rem/1.5 system-ui, sans-serif; font-variant-numeric: tabular-nums; }
main { width: min(100% - 2rem, 60rem); margin-inline: auto; padding-block: 1.5rem 3rem; }
header { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .75rem 1.5rem; }
h1 { font-size: 1.5rem; line-height: 1.2; margin: 0; }
h2 { font-size: 1rem; margin: 2rem 0 .5rem; }
a { color: var(--accent); text-underline-offset: .2em; }
:focus-visible { outline: 3px solid var(--accent); outline-offset: 2px; }
nav { display: flex; gap: .25rem; }
nav a { padding: .5rem .9rem; border-radius: 999px; text-decoration: none; color: var(--text); }
nav a:hover { background: var(--panel); }
nav a[aria-current] { background: var(--accent); color: var(--on-accent); }
p { max-width: 70ch; margin: .5rem 0 0; }
.now { margin-top: 1.25rem; font-size: 1.125rem; }
.now b { font-weight: 650; }
.quiet { color: var(--quiet); }
.warning { display: flex; gap: .75rem; max-width: none; margin-top: 1.25rem; padding: .85rem 1rem; border: 1px solid var(--accent); border-radius: .75rem; }
.warning svg { flex: none; width: 1.25rem; height: 1.25rem; margin-top: .15rem; fill: none; stroke: var(--accent); stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
table, thead, tbody { display: block; }
table { margin-top: 1.25rem; padding: 0 1.25rem .5rem; background: var(--panel); border-radius: 1.25rem; overflow: clip; }
thead { position: sticky; top: 0; z-index: 1; background: var(--panel); border-bottom: 1px solid var(--line); }
tr { display: grid; grid-template-columns: 8rem repeat(7, minmax(0, 1fr)) 11rem; column-gap: .5rem; align-items: end; padding-block: .75rem; }
thead tr { padding-block: .85rem .5rem; }
tbody tr + tr { border-top: 1px solid var(--line); }
th, td { padding: 0; text-align: center; font-weight: 400; min-width: 0; }
thead th { font-size: .875rem; color: var(--quiet); }
.week, thead th:first-child { text-align: left; }
.week, .total { align-self: center; }
.week b, .total b { display: block; font-weight: 650; }
.week, .total { font-size: .875rem; color: var(--quiet); }
.week b { font-size: 1rem; color: var(--text); }
.total, thead th:last-child { text-align: left; padding-left: 1rem; }
.total b { font-size: 1.375rem; line-height: 1.2; color: var(--text); }
.day { font-size: .875rem; line-height: 1.35; }
.day svg { display: block; width: min(100%, 1.5rem); height: ${BAR}px; margin: 2px auto; overflow: visible; }
.day rect { fill: var(--accent); }
.day .partial { fill: none; stroke: var(--accent); stroke-width: 1.5; stroke-dasharray: 4 3; }
.day span { display: block; color: var(--quiet); font-size: .8125rem; }
.sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
.button { display: inline-block; margin-top: 1rem; padding: .6rem 1.2rem; border-radius: 999px; background: var(--accent); color: var(--on-accent); font-weight: 600; text-decoration: none; }
@media (max-width: 48rem) {
  table { padding-inline: .75rem; }
  tr { grid-template-columns: repeat(7, minmax(0, 1fr)); column-gap: .25rem; row-gap: .75rem; padding-block: 1rem; }
  .week { grid-area: 1 / 1 / auto / span 3; align-self: start; }
  .total { grid-area: 1 / 4 / auto / span 4; align-self: start; padding: 0; text-align: right; }
  thead th:first-child, thead th:last-child { position: absolute; clip-path: inset(50%); }
  thead tr { padding-block: .75rem .4rem; }
}
`;

const number = value => value.toLocaleString('en');
// Seven columns on a phone leave room for four digits.
const short = value => value < 10000 ? number(value) : value.toLocaleString('en', { notation: 'compact', maximumFractionDigits: 1 });
const count = (value, noun) => `${number(value)} ${noun}${value === 1 ? '' : 's'}`;
const date = (day, options = { day: 'numeric', month: 'short' }) =>
  new Date(`${day}T00:00Z`).toLocaleDateString('en-GB', { timeZone: 'UTC', ...options });

const documentOf = (nonce, title, body) => `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<title>${title}</title>
<style nonce="${nonce}">${style}</style>
</head>
<body><main>${body}</main></body>
</html>`;

const reading = ({ users, installations }) => users === null
  ? '<b>no reports</b>'
  : `<b>${count(users, 'user')}</b> on ${count(installations, 'installation')}`;

const dayCell = (entry, max) => {
  if (!entry) return '<td role="cell"></td>';
  const label = `<span class="sr">${date(entry.day)}${entry.partial ? ', so far' : ''}: </span>`;
  if (entry.users === null) return `<td role="cell" class="day">${label}<span>none</span></td>`;
  const height = Math.max(2, Math.round(entry.users / max * BAR));
  return `<td role="cell" class="day">${label}${short(entry.users)}<span class="sr"> users, </span>
<svg aria-hidden="true"><rect${entry.partial ? ' class="partial"' : ''} y="${BAR - height}" width="100%" height="${height}" rx="3"/></svg>
<span>${short(entry.installations)}<span class="sr"> installations</span></span></td>`;
};

const totalCell = week => {
  if (week.low === null) return '<td role="cell" class="total">No reports</td>';
  const average = week.average === null ? '' : `${number(Math.round(week.average))} a day on average`;
  const soFar = week.partial ? ' so far' : '';
  // With one day of data, the day is the week.
  const unique = week.unique ?? (week.low === week.high ? week.low : null);
  const lines = unique === null
    ? [average, `${number(week.low)} to ${number(week.high)} unique${soFar}, not measured`]
    : [`<b>${number(unique)}</b> unique${soFar}`, average];
  return `<td role="cell" class="total">${lines.filter(Boolean).join('<br>')}</td>`;
};

const warning = stale => `<p class="warning" role="alert">
<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3 2 21h20L12 3zM12 10v5M12 18v.01"/></svg>
<span>Reports from ${stale.map(day => date(day)).join(', ')} still wait for the hourly cleanup, so new reports are being refused.
A drop today does not mean fewer users. Check the scheduled runs of gooncave-activity in Cloudflare.</span></p>`;

export function page({ today, lastClosed, daily, weekly, stale, empty }, { days, nonce }) {
  const byDay = new Map(daily.map(entry => [entry.day, entry]));
  const max = Math.max(1, ...daily.map(entry => entry.users ?? 0));
  const rows = weekly.toReversed().map(week => {
    const monday = Date.parse(week.start);
    const cells = Array.from({ length: 7 }, (_, i) =>
      dayCell(byDay.get(new Date(monday + i * 86400000).toISOString().slice(0, 10)), max));
    const [year, name] = week.week.split('-W');
    return `<tr role="row"><th role="rowheader" scope="row" class="week"><b>Week ${Number(name)}</b>${date(week.start)} to ${date(week.end)}<span class="sr"> ${year}</span></th>
${cells.join('')}${totalCell(week)}</tr>`;
  });
  const names = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
  return documentOf(nonce, 'GoonCave active users', `
<header><h1>GoonCave active users</h1>
<nav aria-label="Range">${RANGES.map(range =>
    `<a href="/?days=${range}"${range === days ? ' aria-current="page"' : ''}>${range} days</a>`).join('')}</nav></header>
${empty ? '<p class="now">No reports recorded in this range. They appear here once a release with statistics is in use and someone allows them.</p>'
    : `<p class="now">Yesterday: ${reading(lastClosed)}. <span class="quiet">Today so far: ${reading(today)}.</span></p>`}
${stale.length ? warning(stale) : ''}
${empty ? '' : `<table role="table" aria-label="Active users by week, newest first">
<thead role="rowgroup"><tr role="row"><th role="columnheader" scope="col">Week</th>${names.map(name =>
    `<th role="columnheader" scope="col">${name}</th>`).join('')}<th role="columnheader" scope="col">Whole week</th></tr></thead>
<tbody role="rowgroup">${rows.join('')}</tbody></table>`}
<h2>How to read this</h2>
<p>Above each bar are the estimated users of that day, below it their installations. Days and weeks follow UTC. A dashed bar is today, still counting. “None” means that no report was recorded that day.</p>
<p>These are estimates. Only people who allowed statistics are counted. Reinstalling raises the numbers and sharing one library lowers them.</p>
<p>A week is “not measured” when some of its reports came before the app could say which was the first of the week. Its unique users are then somewhere between the busiest day and the sum of its days.</p>`);
}

export const errorPage = ({ nonce }) => documentOf(nonce, 'Statistics unavailable', `
<h1>The statistics could not be read</h1>
<p>The database did not answer, so there is no number to show. Its free daily quota may be used up: it resets at 00:00 UTC.</p>
<a class="button" href="/">Try again</a>`);

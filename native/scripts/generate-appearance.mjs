/** Run with Node 24 after installing the frontend dependencies. */
import { Buffer } from 'node:buffer';
import process from 'node:process';
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire, registerHooks, stripTypeScriptTypes } from 'node:module';
import { URL, pathToFileURL } from 'node:url';
import { extname, resolve } from 'node:path';

const frontend = new URL('../../frontend/', import.meta.url);
const deps = process.env.GOONCAVE_FRONTEND_DEPS
  ? pathToFileURL(resolve(process.env.GOONCAVE_FRONTEND_DEPS, 'package.json')).href
  : new URL('package.json', frontend).href;
const output = new URL('../src/appearance.rs', import.meta.url);

const hooks = registerHooks({
  resolve(specifier, context, next) {
    if (specifier.startsWith('@/')) {
      return next(new URL(`src/${specifier.slice(2)}.ts`, frontend).href, context);
    }
    if (context.parentURL?.includes('/@material/material-color-utilities/')
        && specifier.startsWith('.') && !extname(specifier)) {
      return next(`${specifier}.js`, context);
    }
    if (context.parentURL?.startsWith(frontend.href) && specifier[0] !== '.') {
      return next(specifier, { ...context, parentURL: deps });
    }
    return next(specifier, context);
  },
  load(url, context, next) {
    if (url.startsWith(frontend.href) && url.endsWith('.ts')) {
      return {
        format: 'module',
        shortCircuit: true,
        source: stripTypeScriptTypes(readFileSync(new URL(url), 'utf8'))
      };
    }
    return next(url, context);
  }
});

globalThis.window = {
  localStorage: { getItem: () => null },
  matchMedia: () => ({ matches: false, addEventListener() {} })
};

const { ACCENT_IDS, DEFAULT_ACCENT, accentLabel, accentSwatch } = await import(
  new URL('src/lib/accents.ts', frontend).href
);
const { ACCENT_TOKEN_ROLES, accentScheme } = await import(
  new URL('src/lib/appearanceTheme.ts', frontend).href
);
const { DETAIL_SECTIONS, QUICK_ACTIONS, DEFAULT_APPEARANCE } = await import(new URL('src/stores/appearanceStore.ts', frontend).href);
hooks.deregister();
const variant = id => id[0].toUpperCase() + id.slice(1);

const roles = ['--primary', '--primary-foreground', '--ring', '--accent-link'];
const rgb = (argb) => `0x${(argb & 0xffffff).toString(16).padStart(6, '0')}ff`;
const scheme = (accent, dark) => {
  const values = accentScheme(accent, dark);
  return roles.map((name) => rgb(ACCENT_TOKEN_ROLES[name](values))).join(', ');
};

if (ACCENT_IDS[0] !== DEFAULT_ACCENT) throw new Error('The default accent must start the picker');
const accentRows = ACCENT_IDS.map((accent) => [
  '    AccentData {',
  `        id: ${JSON.stringify(accent)},`,
  `        label: ${JSON.stringify(accentLabel(accent))},`,
  `        swatch: ${accentSwatch(accent).replace('#', '0x')}ff,`,
  `        dark: [${scheme(accent, true)}],`,
  `        light: [${scheme(accent, false)}],`,
  '    },'
].join('\n'));

const css = readFileSync(new URL('src/index.css', frontend), 'utf8');
const readTokens = (selector) => {
  const begin = css.indexOf(`${selector} {`);
  if (begin < 0) throw new Error(`Missing palette selector ${selector}`);
  const body = css.slice(begin, css.indexOf('}', begin));
  return Object.fromEntries([...body.matchAll(/^[ \t]*--([\w-]+):\s*([^;]+);/gm)]
    .map(([, property, value]) => [property, value.trim()]));
};
const dark = readTokens(':root');
const light = { ...dark, ...readTokens(':root:not(.dark)') };
const fields = {
  page: 'page-background',
  background: 'background',
  foreground: 'foreground',
  card: 'card',
  popover: 'popover',
  section: 'section',
  button: 'muted',
  button_hover: 'secondary',
  muted: 'muted',
  muted_foreground: 'muted-foreground',
  outline: 'border',
  input: 'input',
  destructive: 'destructive',
  warning: 'warning',
  warning_foreground: 'warning-foreground',
  success: 'success',
  surface_media: 'surface-media'
};

const byte = (value) => Math.round(value * 255).toString(16).padStart(2, '0');
const hsl = (value) => {
  const match = /^(\d+(?:\.\d+)?)\s+(\d+(?:\.\d+)?)%\s+(\d+(?:\.\d+)?)%(?:\s*\/\s*(\d*\.\d+|\d+))?$/.exec(value);
  if (!match) throw new Error(`Expected an HSL token, received ${value}`);
  const hue = Number(match[1]) % 360;
  const saturation = Number(match[2]) / 100;
  const lightness = Number(match[3]) / 100;
  const alpha = match[4] === undefined ? 1 : Number(match[4]);
  const amplitude = saturation * Math.min(lightness, 1 - lightness);
  const component = (n) => {
    const k = (n + hue / 30) % 12;
    return lightness - amplitude * Math.max(-1, Math.min(k - 3, 9 - k, 1));
  };
  return `0x${[component(0), component(8), component(4), alpha].map(byte).join('')}`;
};

const { transform } = createRequire(deps)('lightningcss');
const app = readFileSync(new URL('src/app.css', frontend), 'utf8');
const rule = (selector) => {
  const start = app.indexOf('\n' + selector + ' {');
  if (start < 0) throw new Error('Missing tag rule ' + selector);
  return app.slice(start, app.indexOf('}', start));
};
const property = (body, name) => {
  const value = body.split(name + ': ')[1]?.split(';')[0];
  if (!value) throw new Error('Missing ' + name + ' in ' + body);
  return value;
};
const defaults = rule('.file-tag-pill,\n.file-tag-heading');
const tagRows = [...app.matchAll(/^\[data-category='(\w+)'\] \{([^}]+)\}/gm), [null, null, '']]
  .map(([, category, overrides]) => {
    const body = overrides + defaults;
    const rgba = (selector, name) => {
      const value = property(rule(selector), name)
        .replaceAll(/var\((--tag-\w+)\)/g, (_, token) => property(body, token));
      const { code } = transform({
        filename: 'app.css', code: Buffer.from('a{color:' + value + '}'),
        targets: { chrome: 80 << 16 }, minify: true
      });
      const hex = /color:#([a-f0-9]{3,6})[;}]/.exec(code.toString())?.[1];
      if (!hex) throw new Error('Cannot convert ' + value);
      return '0x' + (hex.length === 3 ? hex.replace(/./g, '$&$&') : hex) + 'ff';
    };
    const fill = rgba('.file-tag-pill', 'background');
    const ink = rgba('.file-tag-pill', 'color');
    const heading = rgba(':root:not(.dark) .file-tag-heading', 'color');
    return '        ' + (category ? JSON.stringify(category) : '_') +
      ' => (' + [fill, ink, heading].join(', ') + '),';
  });

const base = (name, tokens) => [
  `const ${name}: Palette = Palette {`,
  `    dark: ${name === 'DARK'},`,
  ...Object.entries(fields).map(([field, token]) => `    ${field}: ${hsl(tokens[token])},`),
  ...roles.map((role) => `    ${role.slice(2).replaceAll('-', '_')}: 0,`),
  '};'
].join('\n');

const marker = /\/\/ BEGIN GENERATED APPEARANCE\n[\s\S]*?\/\/ END GENERATED APPEARANCE/;
const original = readFileSync(output, 'utf8');
if (!marker.test(original)) throw new Error('Missing generated appearance markers');
const pages = Object.keys(QUICK_ACTIONS);
const actions = [...new Set(Object.values(QUICK_ACTIONS).flat())];
const replacement = [
  '// BEGIN GENERATED APPEARANCE',
  '// Generated by native/scripts/generate-appearance.mjs.',
  '#[derive(Clone, Copy, Debug, PartialEq, Eq)]',
  'pub(crate) enum Page {',
  ...pages.map(page => `    ${variant(page)},`),
  '}',
  '',
  '#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]',
  '#[serde(rename_all = "lowercase")]',
  'pub(crate) enum Quick {',
  ...actions.map(action => `    ${variant(action)},`),
  '}',
  '',
  `pub(crate) const PAGES: [Page; ${pages.length}] = [${pages.map(p => `Page::${variant(p)}`).join(', ')}];`,
  'impl Page {',
  "    fn key(self) -> &'static str {",
  '        match self {',
  ...pages.map(p => `            Self::${variant(p)} => "${p}",`),
  '        }',
  '    }',
  '',
  "    pub(crate) fn choices(self) -> &'static [Quick] {",
  '        use Quick::*;',
  '        match self {',
  ...pages.map(p => `            Self::${variant(p)} => &[${QUICK_ACTIONS[p].map(variant).join(', ')}],`),
  '        }',
  '    }',
  '',
  '    fn initial(self) -> Quick {',
  '        match self {',
  ...pages.map(p => `            Self::${variant(p)} => Quick::${variant(DEFAULT_APPEARANCE.quickActions[p])},`),
  '        }',
  '    }',
  '}',
  '',
  '#[derive(Clone, Copy, Debug, PartialEq, Eq)]',
  'pub(crate) enum Section {',
  ...DETAIL_SECTIONS.map(({ id }) => `    ${variant(id)},`),
  '}',
  '',
  `pub(crate) const SECTIONS: [(Section, &str, &str); ${DETAIL_SECTIONS.length}] = [`,
  ...DETAIL_SECTIONS.map(({ id, label }) =>
    `    (Section::${variant(id)}, ${JSON.stringify(id)}, ${JSON.stringify(label)}),`
  ),
  '];',
  '',
  `const ACCENT_DATA: [AccentData; ${accentRows.length}] = [`,
  ...accentRows,
  '];',
  '',
  base('DARK', dark),
  '',
  base('LIGHT', light),
  '',
  'pub(crate) fn tag_colors(category: &str) -> (u32, u32, u32) {',
  '    match category {',
  ...tagRows,
  '    }',
  '}',
  '// END GENERATED APPEARANCE'
].join('\n');
const generated = original.replace(marker, replacement);
if (process.argv.includes('--check')) {
  if (generated !== original) throw new Error('Run node native/scripts/generate-appearance.mjs');
} else {
  writeFileSync(output, generated);
}

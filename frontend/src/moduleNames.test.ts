import { expect, it } from 'vitest';

// macOS and Windows find files case-insensitively, so `./DetailLayer` can resolve to
// `detailLayer.ts` there and the iPhone build fails while Linux builds pass.
it('names no two modules of a folder alike but for their case', () => {
  const modules = Object.keys(import.meta.glob('./**/*.{ts,tsx}')).map((path) =>
    path.replace(/\.tsx?$/, '')
  );
  const seen = new Map<string, string>();
  const clashes: string[] = [];
  for (const module of modules) {
    const other = seen.get(module.toLowerCase());
    if (other && other !== module) clashes.push(`${other} / ${module}`);
    seen.set(module.toLowerCase(), module);
  }
  expect(clashes).toEqual([]);
});

it('keeps shared components and helpers in Lu’s Design', () => {
  const sources = import.meta.glob<string>('./**/*.{ts,tsx}', {
    eager: true,
    query: '?raw',
    import: 'default'
  });
  const copies = new Set<string>();
  for (const [path, source] of Object.entries(sources)) {
    if (path.startsWith('./components/ui/') && !path.includes('.test.')) copies.add(path);
    for (const [, helper, name] of source.matchAll(/from ['"]lus-design\/(helpers\/)?([^'"]+)['"]/g)) {
      const local = `./${name}.${helper ? 'ts' : 'tsx'}`;
      if (local in sources) copies.add(local);
    }
  }
  expect([...copies]).toEqual([]);
});

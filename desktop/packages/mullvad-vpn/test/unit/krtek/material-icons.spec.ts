import fs from 'fs';
import path from 'path';
import { describe, expect, it } from 'vitest';

const root = path.resolve(import.meta.dirname, '../../..');

// A name without a file would be drawn as a filled square.
describe('Material icons', () => {
  it('should have a file for every name', () => {
    const source = fs.readFileSync(
      path.join(root, 'src/renderer/lib/krtek/MaterialIcon.tsx'),
      'utf8',
    );
    const union = source.slice(
      source.indexOf('MaterialIconName ='),
      source.indexOf(';\n\ninterface'),
    );
    const names = [...union.matchAll(/'([a-z-]+)'/g)].map(([, name]) => `${name}.svg`);
    const files = fs.readdirSync(path.join(root, 'assets/icons/material'));

    expect(names.length).toBeGreaterThan(0);
    expect(names.sort()).toEqual(files.sort());
  });
});

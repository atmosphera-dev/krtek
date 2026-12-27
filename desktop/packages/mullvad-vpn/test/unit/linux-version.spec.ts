import { execFileSync } from 'child_process';
import fs from 'fs';
import { createRequire } from 'module';
import { describe, expect, it } from 'vitest';

const { linuxVersion } = createRequire(import.meta.url)('../../tasks/linux-version.cjs') as {
  linuxVersion: (productVersion: string, getCommitTime: () => number) => string;
};

const seconds = (time: string) => Date.parse(time) / 1000;
const earlier = seconds('2026-12-27T05:12:33Z');
const later = seconds('2026-12-27T05:31:45Z');
const dpkg = '/usr/bin/dpkg';

function isNewer(version: string, than: string): boolean {
  try {
    execFileSync(dpkg, ['--compare-versions', version, 'gt', than]);
    return true;
  } catch {
    return false;
  }
}

describe('Version of the Linux packages', () => {
  it('should not change releases', () => {
    const noTime = () => {
      throw new Error('A release does not need the time of its commit');
    };
    expect(linuxVersion('2026.5', noTime)).toBe('2026.5');
    expect(linuxVersion('2026.5-beta1', noTime)).toBe('2026.5~beta1');
    expect(linuxVersion('2026.5-alpha2', noTime)).toBe('2026.5-alpha2');
  });

  it('should have the time of the commit in development builds', () => {
    expect(linuxVersion('2026.5-dev-9f2b5b', () => later)).toBe('2026.5-dev-20261227053145-9f2b5b');
    expect(linuxVersion('2026.5-beta1-dev-9f2b5b', () => later)).toBe(
      '2026.5~beta1-dev-20261227053145-9f2b5b',
    );
  });

  it.runIf(fs.existsSync(dpkg))('should make a later build the newer one for dpkg', () => {
    const newer = linuxVersion('2026.5-dev-000000', () => later);
    const older = linuxVersion('2026.5-dev-ffffff', () => earlier);
    expect(isNewer(newer, older)).toBe(true);
    // Builds from before the time was part of the version.
    for (const old of ['74855d', 'ee348b', '9f2b5b', '999999', 'ffffff']) {
      expect(isNewer(newer, `2026.5-dev-${old}`)).toBe(true);
    }
    expect(isNewer('2026.6', newer)).toBe(true);
    expect(isNewer('2026.6~beta1', newer)).toBe(true);
  });
});

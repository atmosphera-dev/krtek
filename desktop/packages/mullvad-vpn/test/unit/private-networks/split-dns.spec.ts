import fs from 'fs';
import path from 'path';
import { describe, expect, it } from 'vitest';

import { createRow } from '../../../src/renderer/features/private-networks/utils/rows';
import {
  domainRowProblem,
  initialSplitDnsDraft,
  needsPathSelection,
  resolverProblem,
  rulesForResolver,
  sameSplitDnsDraft,
  selectedLocalRuleId,
  selectPath,
  SplitDnsDraft,
  splitDnsDraftFrom,
  splitDnsForImport,
  splitDnsPaths,
  splitDnsProblem,
  withSplitDns,
} from '../../../src/renderer/features/private-networks/utils/split-dns-draft';
import {
  canReachThrough,
  domainText,
  effectivePath,
  normalizeDomain,
  splitDnsPolicyProblem,
} from '../../../src/renderer/features/private-networks/utils/split-dns-policy';
import { SplitDnsPolicy } from '../../../src/shared/private-networks/types';
import {
  importPreview,
  localNetworkAccess,
  localRule,
  otherRuleId,
  ruleId,
  tunnelId,
  wireGuardTunnel,
} from './fixtures';

const rule = localRule();
const tunnel = wireGuardTunnel();
const splitDns: SplitDnsPolicy = {
  enabled: true,
  suffixes: ['home.'],
  resolver: '192.168.1.1',
  localRuleId: ruleId,
};
const rows = (...texts: string[]) => texts.map(createRow);

describe('Split DNS domains', () => {
  it('should agree with the daemon and Android on the shared list', () => {
    const fixture = path.resolve(
      import.meta.dirname,
      '../../../../../../test/fixtures/split_dns_names.json',
    );
    const names = JSON.parse(fs.readFileSync(fixture, 'utf8')) as {
      accepted: Array<{ input: string; canonical: string }>;
      rejected: string[];
    };
    expect(names.accepted.length).toBeGreaterThan(0);
    for (const { input, canonical } of names.accepted) {
      expect(normalizeDomain(input), input).toBe(canonical);
    }
    for (const input of names.rejected) {
      expect(normalizeDomain(input), input).toBeUndefined();
    }
  });

  it('should not let a URL change the meaning of a name', () => {
    for (const input of ['home?a', 'home#a', 'a%2eb', 'a b', 'a\tb', '127.1', '0x7f.1']) {
      expect(normalizeDomain(input), input).toBeUndefined();
    }
    expect(normalizeDomain('a'.repeat(64))).toBeUndefined();
    expect(normalizeDomain(`${'a'.repeat(63)}.home`)).toBeDefined();
    expect(normalizeDomain(new Array<string>(128).fill('a').join('.'))).toBeUndefined();
  });

  it('should hide the final dot only of a valid name', () => {
    expect(domainText('home.')).toBe('home');
    expect(domainText('HOME.')).toBe('HOME.');
    expect(domainText('https://home.')).toBe('https://home.');
  });
});

// The same cases as Android's SplitDnsPolicyTest.
describe('Split DNS settings', () => {
  it('should check that the tunnel can reach the server', () => {
    const wide = wireGuardTunnel({
      peerAllowedIps: ['0.0.0.0/0', 'fd00::/64'],
      addresses: ['10.0.0.2/32'],
    });
    expect(canReachThrough(wide, '10.0.0.1')).toBe(true);
    for (const server of [
      '0.0.0.0',
      '127.0.0.1',
      '224.0.0.1',
      '255.255.255.255',
      'fd00::53',
      '10.0.0.2',
      'router.home',
    ]) {
      expect(canReachThrough(wide, server), server).toBe(false);
    }
    expect(canReachThrough({ ...wide, peerAllowedIps: ['192.168.1.0/24'] }, '10.0.0.1')).toBe(
      false,
    );
  });

  it('should never guess "automatic" from old settings with two associations', () => {
    const both = { ...splitDns, tunnel: { id: tunnelId } };
    expect(effectivePath(both)).toBeUndefined();
    expect(splitDnsPolicyProblem(both, [rule], [tunnel])).toBe('conflicting-paths');
    expect(effectivePath({ ...both, path: 'automatic' })).toBe('automatic');
    expect(effectivePath({ ...both, localRuleId: undefined })).toBe('tunnel');
    expect(effectivePath(splitDns)).toBe('local');
  });

  it('should require everything only when it is on', () => {
    const problem = (change: Partial<SplitDnsPolicy>) =>
      splitDnsPolicyProblem({ ...splitDns, ...change }, [rule], [tunnel]);
    expect(problem({})).toBeUndefined();
    expect(problem({ suffixes: [] })).toBe('missing-domain');
    expect(problem({ suffixes: [], enabled: false })).toBeUndefined();
    expect(problem({ suffixes: ['*.home'], enabled: false })).toBe('invalid-domain');
    expect(problem({ resolver: undefined })).toBe('missing-resolver');
    expect(problem({ localRuleId: undefined })).toBe('missing-association');
    expect(problem({ localRuleId: otherRuleId })).toBe('unknown-association');
    expect(problem({ resolver: '10.0.0.1' })).toBe('resolver-not-covered');
    const throughTunnel = { localRuleId: undefined, tunnel: { id: tunnelId } };
    expect(problem(throughTunnel)).toBeUndefined();
    expect(problem({ ...throughTunnel, tunnel: {} })).toBe('missing-association');
    expect(problem({ ...throughTunnel, tunnel: { id: ruleId } })).toBe('unknown-association');
    expect(problem({ ...throughTunnel, resolver: '10.0.0.2' })).toBe(
      'tunnel-cannot-reach-resolver',
    );
  });
});

// The same cases as Android's SplitDnsDraftTest.
describe('Split DNS draft', () => {
  const draft = splitDnsDraftFrom(splitDns);
  const policy = localNetworkAccess({ rules: [rule] });
  const save = (draft: SplitDnsDraft, current = policy) => withSplitDns(current, draft)?.splitDns;

  it('should give back the settings that it was opened with', () => {
    expect(draft.domains[0].text).toBe('home');
    expect(save(draft)).toEqual(splitDns);
    const off = { enabled: false, suffixes: [] };
    expect(save(splitDnsDraftFrom(off), localNetworkAccess())).toEqual(off);
    const noProfile = { ...off, tunnel: {} };
    expect(splitDnsDraftFrom(noProfile).path).toBe('tunnel');
    expect(save(splitDnsDraftFrom(noProfile), localNetworkAccess())).toEqual(noProfile);
  });

  it('should keep invalid stored text for repair', () => {
    const invalid = '  https://wrong.example/  ';
    const opened = splitDnsDraftFrom({ ...splitDns, suffixes: [invalid] });
    expect(opened.domains[0].text).toBe(invalid);
    expect(splitDnsProblem(opened, [rule])).toBe('invalid-domain');
    expect(save(opened)).toBeUndefined();
  });

  it('should find names that are the same domain', () => {
    const domains = rows('HOME.', '.home', 'nas.home', '');
    const repeated = { ...draft, domains };
    expect(splitDnsProblem(repeated, [rule])).toBe('duplicate-domain');
    expect(domains.map((row) => domainRowProblem(repeated, row))).toEqual([
      'duplicate-domain',
      'duplicate-domain',
      undefined,
      undefined,
    ]);
    expect(save({ ...draft, domains: rows('.home', 'nas.home', '') })?.suffixes).toEqual([
      'home.',
      'nas.home.',
    ]);
  });

  it('should name the first field to correct', () => {
    const problem = (change: Partial<SplitDnsDraft>) =>
      splitDnsProblem({ ...draft, ...change }, [rule], tunnel);
    expect(problem({})).toBeUndefined();
    expect(problem({ domains: [] })).toBe('missing-domain');
    expect(problem({ resolver: '' })).toBe('invalid-resolver');
    expect(problem({ resolver: 'router.home' })).toBe('invalid-resolver');
    expect(problem({ localRuleId: undefined })).toBe('missing-local-rule');
    expect(problem({ localRuleId: otherRuleId })).toBe('resolver-not-covered');
    expect(problem({ resolver: '172.16.0.1' })).toBe('resolver-not-covered');
    expect(resolverProblem({ ...draft, resolver: '' })).toBeUndefined();
    expect(resolverProblem({ ...draft, resolver: 'x' })).toBe('invalid-resolver');
  });

  it('should replace nothing but split DNS', () => {
    const current = localNetworkAccess({
      rules: [localRule({ id: otherRuleId, enabled: false }), rule],
      skipLocalRulesForExcludedApps: false,
    });
    expect(withSplitDns(current, draft)).toEqual({ ...current, splitDns });
    // Two rules with one ID are damaged already, and stay as they are.
    const damaged = { ...current, rules: [rule, rule] };
    expect(withSplitDns(damaged, draft)).toEqual({ ...damaged, splitDns });
  });

  it('should need the tunnel that was chosen', () => {
    const throughTunnel = selectPath(draft, 'tunnel', tunnelId, false);
    const current = localNetworkAccess({ tunnels: [tunnel] });
    expect(save(throughTunnel, current)).toEqual({
      ...splitDns,
      localRuleId: undefined,
      tunnel: { id: tunnelId },
    });
    expect(splitDnsProblem(throughTunnel, [], undefined)).toBe('missing-tunnel');
    expect(needsPathSelection(throughTunnel, undefined)).toBe(true);
    expect(needsPathSelection(throughTunnel, tunnel)).toBe(false);
    const elsewhere = { ...throughTunnel, resolver: '172.16.0.1' };
    expect(splitDnsProblem(elsewhere, [], tunnel)).toBe('tunnel-cannot-reach-resolver');
    expect(resolverProblem(elsewhere, tunnel)).toBe('tunnel-cannot-reach-resolver');
  });

  it('should keep contradicting settings until the user chooses', () => {
    const both = { ...splitDns, tunnel: { id: tunnelId } };
    const current = localNetworkAccess({ rules: [rule], tunnels: [tunnel], splitDns: both });
    const opened = splitDnsDraftFrom(both);
    expect(opened).toMatchObject({ path: 'tunnel', tunnelId, localRuleId: ruleId });
    expect(splitDnsProblem(opened, [rule], tunnel)).toBe('conflicting-paths');
    expect(save(opened, current)).toBeUndefined();
    expect(save(selectPath(opened, 'local', undefined, false), current)).toEqual(splitDns);
    const stray = splitDnsDraftFrom({ ...both, path: 'local' });
    expect(splitDnsProblem(stray, [rule], tunnel)).toBe('conflicting-paths');
  });

  it('should start with a server that both paths can reach', () => {
    const home = wireGuardTunnel({
      peerAllowedIps: ['0.0.0.0/0'],
      dnsServers: ['router.home', '10.0.0.2', '10.0.0.1', '192.168.1.1'],
    });
    expect(initialSplitDnsDraft(localNetworkAccess()).enabled).toBe(false);
    expect(initialSplitDnsDraft(policy)).toMatchObject({ path: 'local', localRuleId: ruleId });
    expect(initialSplitDnsDraft(localNetworkAccess({ tunnels: [home] }))).toMatchObject({
      path: 'tunnel',
      resolver: '10.0.0.1',
      importedResolver: true,
    });
    const both = initialSplitDnsDraft({ ...policy, tunnels: [home] });
    expect(both).toMatchObject({ path: 'automatic', resolver: '192.168.1.1', domains: [] });
    expect(selectedLocalRuleId(both, [rule])).toBe(ruleId);
  });

  it('should offer only paths that exist', () => {
    expect(splitDnsPaths(false, false)).toEqual([]);
    expect(splitDnsPaths(true, true)).toEqual(['automatic', 'tunnel', 'local']);
    expect(splitDnsPaths(true, true, true)).toEqual(['automatic', 'tunnel']);
  });

  it('should let the user choose between rules that both fit', () => {
    const second = localRule({ id: otherRuleId });
    const rules = [rule, second];
    expect(rulesForResolver(rules, undefined)).toEqual([]);
    expect(rulesForResolver(rules, '192.168.1.1')).toEqual(rules);
    const initial = {
      ...initialSplitDnsDraft(localNetworkAccess({ rules })),
      resolver: '192.168.1.1',
    };
    expect(selectedLocalRuleId(initial, rules)).toBeUndefined();
    const chosen = { ...initial, localRuleId: otherRuleId, explicitLocalRule: true };
    // A chosen rule isn't replaced behind the user's back, even when it is gone.
    expect(selectedLocalRuleId(chosen, [rule])).toBe(otherRuleId);
  });

  it('should notice changes but not new row IDs or empty rows', () => {
    const reopened = splitDnsDraftFrom(splitDns);
    expect(sameSplitDnsDraft(draft, reopened)).toBe(true);
    expect(sameSplitDnsDraft(draft, { ...draft, domains: rows('home', '') })).toBe(true);
    expect(sameSplitDnsDraft(draft, { ...draft, enabled: false })).toBe(false);
    expect(sameSplitDnsDraft(draft, { ...draft, localRuleId: undefined })).toBe(false);
  });

  it('should be complete before it is saved with an import', () => {
    const preview = importPreview();
    const initial = initialSplitDnsDraft(localNetworkAccess(), {
      ...preview,
      id: preview.draftId,
      enabled: false,
    });
    expect(splitDnsForImport(initial, [], preview)).toBeUndefined();
    expect(splitDnsForImport({ ...initial, domains: rows('home') }, [], preview)).toEqual({
      enabled: true,
      suffixes: ['home.'],
      resolver: '10.8.0.1',
      tunnel: {},
      path: 'tunnel',
    });
  });
});

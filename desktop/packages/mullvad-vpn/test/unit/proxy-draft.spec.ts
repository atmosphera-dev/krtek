import { describe, expect, it } from 'vitest';

import {
  hasProxyDraftChanged,
  isSameProxyDraft,
  ProxyDraft,
  updateProxyDrafts,
} from '../../src/renderer/components/proxy-draft';

const empty: ProxyDraft = { type: 'socks5-remote', ip: '', port: undefined };

describe('Draft of a proxy', () => {
  it('should be the same only with the same type and values', () => {
    expect(isSameProxyDraft(empty, { ...empty })).toBe(true);
    expect(isSameProxyDraft(empty, { type: 'socks5-remote', ip: '' })).toBe(true);
    expect(isSameProxyDraft(empty, { ...empty, port: 1 })).toBe(false);
    expect(isSameProxyDraft(empty, { ...empty, type: 'shadowsocks' })).toBe(false);
  });

  it('should have changed until the first values are back', () => {
    const opened = updateProxyDrafts(undefined, empty);
    const typed = updateProxyDrafts(opened, { ...empty, ip: 'not an address' });

    expect(hasProxyDraftChanged(undefined)).toBe(false);
    expect(hasProxyDraftChanged(opened)).toBe(false);
    expect(hasProxyDraftChanged(typed)).toBe(true);
    expect(hasProxyDraftChanged(updateProxyDrafts(typed, { ...empty }))).toBe(false);
  });

  it('should stay the same object without a change', () => {
    const opened = updateProxyDrafts(undefined, empty);
    expect(updateProxyDrafts(opened, { ...empty })).toBe(opened);
  });
});

import { CustomProxy } from '../../shared/daemon-rpc-types';

// What is in the fields of a proxy, also while it isn't complete or wrong.
export type ProxyDraft = { type: CustomProxy['type'] } & Readonly<
  Record<string, string | number | boolean | undefined>
>;

export interface ProxyDrafts {
  initial: ProxyDraft;
  current: ProxyDraft;
}

export function isSameProxyDraft(a: ProxyDraft, b: ProxyDraft): boolean {
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  return [...keys].every((key) => a[key] === b[key]);
}

// The first draft is what the form was opened with. Returns the same object when nothing changed.
export function updateProxyDrafts(drafts: ProxyDrafts | undefined, draft: ProxyDraft): ProxyDrafts {
  if (drafts && isSameProxyDraft(drafts.current, draft)) {
    return drafts;
  }
  return { initial: drafts?.initial ?? draft, current: draft };
}

export function hasProxyDraftChanged(drafts: ProxyDrafts | undefined): boolean {
  return drafts !== undefined && !isSameProxyDraft(drafts.initial, drafts.current);
}

import { useCallback, useState } from 'react';

import { LocalNetworkAccess, LocalRule } from '../../../../shared/private-networks/types';
import { tunnelOf } from '../utils/policy';
import {
  isSplitDnsEditorDirty,
  openSplitDnsEditor,
  prepareSplitDns,
  rebaseSplitDnsEditor,
  withStagedRule,
} from '../utils/prepared-change';
import { SplitDnsDraft, splitDnsPaths } from '../utils/split-dns-draft';
import { problemText } from '../utils/texts';
import { useLocalNetworkAccess } from './use-local-network-access';
import { usePolicyChange } from './use-policy-change';

/**
 * The split DNS editor. `opened` are the settings when it opened. The fields themselves are the
 * same as in a WireGuard import: draw both with `splitDnsFields`. A `draft` continues an earlier edit.
 */
export function useSplitDnsEditor(
  opened: LocalNetworkAccess,
  options?: { turnOn?: boolean; stagedRule?: LocalRule; draft?: SplitDnsDraft },
) {
  const { policy: current } = useLocalNetworkAccess();
  const policy = current ?? opened;
  const { saving, problem, save: savePolicy, clearProblem } = usePolicyChange();
  const [state, setState] = useState(() => {
    const state = openSplitDnsEditor(opened, options);
    return options?.draft ? { ...state, draft: options.draft } : state;
  });

  /** Takes the functions in utils/split-dns-draft.ts, such as `selectPath`. */
  const update = useCallback(
    (change: (draft: SplitDnsDraft) => SplitDnsDraft) => {
      clearProblem();
      setState((state) => ({ ...state, draft: change(state.draft) }));
    },
    [clearProblem],
  );
  /** Resolves to true when the editor can close. */
  const save = useCallback(async () => {
    const prepared = prepareSplitDns(policy, state);
    if (prepared.type === 'problem' && prepared.problem === 'conflict') {
      setState(rebaseSplitDnsEditor(policy, state));
    }
    return savePolicy(prepared);
  }, [policy, state, savePolicy]);

  const candidate = withStagedRule(policy, state) ?? policy;
  const tunnel = tunnelOf(candidate);
  const dirty = isSplitDnsEditorDirty(state);
  const prepared = prepareSplitDns(policy, state);
  const isComplete =
    prepared.type === 'change' || (prepared.type === 'problem' && prepared.problem === 'conflict');

  return {
    draft: state.draft,
    rules: candidate.rules,
    tunnel,
    paths: splitDnsPaths(tunnel !== undefined, candidate.rules.length > 0),
    /** Pass to `selectPath`. */
    explicitPath: policy.supportsSplitDnsPaths,
    turnsOn: state.fresh,
    savesRule: state.stagedRule !== undefined,
    dirty,
    canSave: dirty && isComplete && !saving,
    saving,
    errorText: problem && problemText(problem),
    update,
    save,
  };
}

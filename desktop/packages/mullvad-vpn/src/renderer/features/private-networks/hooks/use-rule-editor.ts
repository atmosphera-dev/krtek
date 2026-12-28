import { useCallback, useEffect, useState } from 'react';

import { LocalRule } from '../../../../shared/private-networks/types';
import { useSelector } from '../../../redux/store';
import { maxWifiNamesPerRule } from '../utils/policy';
import { prepareRule } from '../utils/prepared-change';
import { Row } from '../utils/rows';
import {
  RuleDraft,
  ruleFromDraft,
  ruleRangeProblem,
  suggestedRuleRange,
} from '../utils/rule-draft';
import { isRuleEditorDirty, RuleEditor } from '../utils/rule-editor';
import { problemText, wifiRequestText } from '../utils/texts';
import { useLocalNetworkAccess } from './use-local-network-access';
import { useObservable } from './use-observable';
import { usePolicyChange } from './use-policy-change';

/** "Add rule" without a rule, "Edit rule" with the one that was clicked. */
export function useRuleEditor(original?: LocalRule) {
  const { policy } = useLocalNetworkAccess();
  const connectedWifi = useSelector(
    (state) => state.privateNetworks.localNetworkStatus?.connectedWifi,
  );
  const {
    saving,
    problem,
    save: savePolicy,
    clearProblem,
  } = usePolicyChange({ keepsEntries: true });
  const [editor] = useState(() => new RuleEditor(original));
  const state = useObservable(editor);
  const { draft } = state;

  useEffect(() => editor.onConnectedWifi(connectedWifi), [editor, connectedWifi]);
  useEffect(() => editor.dispose, [editor]);

  /** Use `typeRuleWifiName` for the Wi-Fi fields, so that a changed name is taken as text. */
  const update = useCallback(
    (change: (draft: RuleDraft) => RuleDraft) => {
      clearProblem();
      editor.update(change);
    },
    [editor, clearProblem],
  );
  const fillConnectedWifi = useCallback(() => {
    clearProblem();
    editor.fillConnectedWifi(connectedWifi);
  }, [editor, connectedWifi, clearProblem]);
  /** Resolves to true when the editor can close. */
  const save = useCallback(async () => {
    const { draft, original } = editor.getState();
    return policy
      ? savePolicy(policy, (policy) => prepareRule(policy, original, draft), editor.rebase)
      : false;
  }, [policy, editor, savePolicy]);

  const suggestion = problem === 'invalid-rule' ? suggestedRuleRange(draft) : undefined;

  return {
    draft,
    dirty: isRuleEditorDirty(state),
    saving,
    errorText: problem && problemText(problem),
    /** The network to offer when an address was entered instead. */
    suggestedRange: suggestion,
    /** The rule as it would be saved, for repairing split DNS together with a first rule. */
    rule: ruleFromDraft(draft),
    canAddWifiName: draft.wifiNames.length < maxWifiNamesPerRule,
    wifiText: state.wifiProblem && wifiRequestText(state.wifiProblem),
    rangeProblemText,
    update,
    fillConnectedWifi,
    save,
  };
}

function rangeProblemText(row: Row): string | undefined {
  const problem = ruleRangeProblem(row.text);
  return problem && problemText(problem);
}

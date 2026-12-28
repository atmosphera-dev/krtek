import { useCallback, useState } from 'react';

import { LocalNetworkAccess, WireGuardConditions } from '../../../../shared/private-networks/types';
import { wifiNameText } from '../../../../shared/private-networks/wifi-name';
import { useSelector } from '../../../redux/store';
import {
  addRange,
  addWifiName,
  ConditionsDraft,
  conditionsDraft,
  conditionsProblem,
  currentSubnet,
  hasPendingEntry,
  previewConditions,
} from '../utils/conditions';
import { tunnelOf } from '../utils/policy';
import { prepareConditions } from '../utils/prepared-change';
import { sameValue } from '../utils/same-value';
import {
  currentNetworkText,
  futureConditionsText,
  liveConditionsText,
  problemText,
} from '../utils/texts';
import { useLocalNetworkAccess } from './use-local-network-access';
import { useObservesNetworks } from './use-observes-networks';
import { usePolicyChange } from './use-policy-change';

const noConditions: WireGuardConditions = {
  enabled: false,
  mode: 'pause-on-match',
  wifiNames: [],
  cidrs: [],
};

/** "Auto-switch WireGuard". `opened` are the settings when the page opened. */
export function useConditionsEditor(opened: LocalNetworkAccess) {
  const { policy } = useLocalNetworkAccess();
  const status = useSelector((state) => state.privateNetworks.wireGuardStatus);
  const observesNetworks = useObservesNetworks();
  const {
    saving,
    problem,
    save: savePolicy,
    clearProblem,
  } = usePolicyChange({ keepsEntries: true });
  const [shown, setShown] = useState(opened);
  const shownConditions = tunnelOf(shown)?.conditions ?? noConditions;
  const [draft, setDraft] = useState(() => conditionsDraft(shownConditions));

  /** Takes the functions in utils/conditions.ts, such as `addTypedWifiName`. */
  const update = useCallback(
    (change: (draft: ConditionsDraft) => ConditionsDraft) => {
      clearProblem();
      setDraft(change);
    },
    [clearProblem],
  );
  /** Resolves to true when the editor can close. */
  const save = useCallback(
    async () =>
      policy
        ? savePolicy(
            policy,
            (policy) => prepareConditions(policy, shown, draft),
            // The user has seen the message, so a second save may replace what is stored.
            setShown,
          )
        : false,
    [policy, shown, draft, savePolicy],
  );

  const network = status?.network;
  const wifiName = network?.wifiName;
  const subnet = currentSubnet(network);
  const addCurrentWifi = useCallback(
    () => update((draft) => addWifiName(draft, wifiName)),
    [update, wifiName],
  );
  const addCurrentSubnet = useCallback(
    () => update((draft) => (subnet === undefined ? draft : addRange(draft, subnet))),
    [update, subnet],
  );

  const tunnel = (policy && tunnelOf(policy)) ?? tunnelOf(shown);
  const draftProblem = conditionsProblem(draft);
  const changed = !sameValue(draft.conditions, tunnel?.conditions);

  return {
    draft,
    dirty: hasPendingEntry(draft) || !sameValue(draft.conditions, shownConditions),
    canSave: draftProblem === undefined && !saving,
    saving,
    // Otherwise as on Android: one text for every failed save on this page, and what to correct.
    errorText: problem
      ? problemText(
          problem === 'unsupported' || problem === 'conflict' ? problem : 'conditions-save-failed',
        )
      : draftProblem && problemText(draftProblem),
    wifiProblemText: draft.wifiProblem && problemText(draft.wifiProblem),
    cidrProblemText: draft.cidrProblem && problemText(draft.cidrProblem),
    networkText: observesNetworks ? currentNetworkText(network) : problemText('unsupported'),
    liveText:
      tunnel &&
      liveConditionsText(tunnel, status?.state, previewConditions(tunnel.conditions, network)),
    /** Only while there is a change to save. Keep its line reserved. */
    futureText:
      observesNetworks && tunnel?.enabled && changed && draftProblem === undefined
        ? futureConditionsText(previewConditions(draft.conditions, network), tunnel, status?.state)
        : undefined,
    /** Missing hides nothing: dim "Add current Wi-Fi" and "Add current subnet" instead. */
    currentWifi: wifiName,
    currentWifiText: wifiName && wifiNameText(wifiName),
    currentSubnet: subnet,
    update,
    addCurrentWifi,
    addCurrentSubnet,
    save,
  };
}

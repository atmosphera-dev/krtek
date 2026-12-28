import { useCallback, useState } from 'react';

import { LocalNetworkAccess, WireGuardTunnel } from '../../../../shared/private-networks/types';
import { tunnelOf } from '../utils/policy';
import { prepareRanges } from '../utils/prepared-change';
import { defaultRoutes, rangeRowProblem } from '../utils/ranges';
import { createRow, Row, rowTexts } from '../utils/rows';
import { sameValue } from '../utils/same-value';
import { problemText } from '../utils/texts';
import { useLocalNetworkAccess } from './use-local-network-access';
import { usePolicyChange } from './use-policy-change';

/** "Edit routed ranges". Later changes to `tunnel` don't touch what the user is editing. */
export function useRangesEditor(tunnel: WireGuardTunnel) {
  const { policy } = useLocalNetworkAccess();
  const {
    saving,
    problem,
    save: savePolicy,
    clearProblem,
  } = usePolicyChange({ keepsEntries: true });
  const [shown, setShown] = useState(tunnel);
  const [ranges, setRows] = useState(() => tunnel.routedPrefixes.map(createRow));

  const setRanges = useCallback(
    (rows: Row[]) => {
      clearProblem();
      setRows(rows);
    },
    [clearProblem],
  );
  // The user has seen the message, so a second save may replace what is stored.
  const rebase = useCallback(
    (policy: LocalNetworkAccess) => setShown((shown) => tunnelOf(policy) ?? shown),
    [],
  );
  /** Resolves to true when the editor can close. */
  const save = useCallback(
    async () =>
      policy ? savePolicy(policy, (policy) => prepareRanges(policy, shown, ranges), rebase) : false,
    [policy, shown, ranges, savePolicy, rebase],
  );

  return {
    ranges,
    defaultRoutes: defaultRoutes(shown.peerAllowedIps),
    dirty: !sameValue(rowTexts(ranges), shown.routedPrefixes),
    saving,
    errorText: problem && problemText(problem),
    rangeProblemText,
    setRanges,
    save,
  };
}

function rangeProblemText(row: Row): string | undefined {
  const problem = rangeRowProblem(row.text);
  return problem && problemText(problem);
}

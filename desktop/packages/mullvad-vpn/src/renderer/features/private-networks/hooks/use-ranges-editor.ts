import { useCallback, useState } from 'react';

import { WireGuardTunnel } from '../../../../shared/private-networks/types';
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
  const { saving, problem, save: savePolicy, clearProblem } = usePolicyChange();
  const [shown] = useState(tunnel);
  const [ranges, setRows] = useState(() => tunnel.routedPrefixes.map(createRow));

  const setRanges = useCallback(
    (rows: Row[]) => {
      clearProblem();
      setRows(rows);
    },
    [clearProblem],
  );
  /** Resolves to true when the editor can close. */
  const save = useCallback(
    async () => (policy ? savePolicy(prepareRanges(policy, shown, ranges)) : false),
    [policy, shown, ranges, savePolicy],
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

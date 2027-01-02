import { useCallback, useRef, useState } from 'react';

import { LocalNetworkAccess, PolicyChangeError } from '../../../../shared/private-networks/types';
import { useAppContext } from '../../../context';
import { makeChange } from '../utils/make-change';
import { PreparedChange } from '../utils/prepared-change';
import { EditorProblem } from '../utils/texts';
import { useKeepPage } from './use-keep-page';

/** What the user is told about a change that was not saved. */
function changeProblem(
  error: Exclude<PolicyChangeError, 'conflict'>,
  away: boolean,
): EditorProblem {
  switch (error) {
    case 'invalid':
      return 'invalid-rule';
    case 'failed':
      return away ? 'service-away' : 'save-failed';
    default:
      return error;
  }
}

/**
 * Saves one change at a time, see `makeChange`. The page stays open meanwhile. With `keepsEntries`
 * it also does when the daemon stays away, until the user closes it.
 */
export function usePolicyChange({ keepsEntries = false } = {}) {
  const { privateNetworks } = useAppContext();
  const busy = useRef(false);
  // What the last conflict was with. It only counts while the store still has the very settings from
  // before. Later ones can have the same content again.
  const conflict = useRef<{ shown: LocalNetworkAccess; policy: LocalNetworkAccess }>(undefined);
  const [saving, setSaving] = useState(false);
  const [problem, setProblem] = useState<EditorProblem>();
  const [isDaemonAway, setIsDaemonAway] = useState(false);
  useKeepPage(saving || (keepsEntries && isDaemonAway));

  /**
   * Resolves to true if the settings are now as the user wanted. An editor gets the settings that
   * its change is in conflict with, so that the next save can replace what the user was told about.
   */
  const save = useCallback(
    async (
      shown: LocalNetworkAccess,
      prepare: (policy: LocalNetworkAccess) => PreparedChange,
      onConflict?: (policy: LocalNetworkAccess) => void,
    ): Promise<boolean> => {
      if (busy.current) {
        return false;
      }
      busy.current = true;
      const isLate = conflict.current?.shown === shown;
      const newest = isLate ? conflict.current!.policy : shown;
      conflict.current = undefined;
      setSaving(true);
      setProblem(undefined);
      setIsDaemonAway(false);
      try {
        const outcome = await makeChange(
          newest,
          prepare,
          (policy) => privateNetworks.setPolicy(policy),
          (change) => privateNetworks.readPolicy(change),
        );
        if (outcome.type === 'problem') {
          setProblem(outcome.problem);
          if (outcome.problem === 'conflict') {
            conflict.current = { shown, policy: outcome.policy };
            onConflict?.(outcome.policy);
          }
        } else if (outcome.type === 'error') {
          setProblem(changeProblem(outcome.error, outcome.away));
          setIsDaemonAway(outcome.away);
        }
        return outcome.type === 'success';
      } catch {
        setProblem('save-failed');
        return false;
      } finally {
        busy.current = false;
        setSaving(false);
      }
    },
    [privateNetworks],
  );

  const clearProblem = useCallback(() => setProblem(undefined), []);

  return { saving, problem, save, clearProblem };
}

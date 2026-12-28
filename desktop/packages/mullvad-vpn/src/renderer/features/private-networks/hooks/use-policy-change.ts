import { useCallback, useRef, useState } from 'react';

import { LocalNetworkAccess, PolicyChangeError } from '../../../../shared/private-networks/types';
import { useAppContext } from '../../../context';
import { makeChange } from '../utils/make-change';
import { PreparedChange } from '../utils/prepared-change';
import { EditorProblem } from '../utils/texts';
import { useKeepPage } from './use-keep-page';

const changeProblems: Record<Exclude<PolicyChangeError, 'conflict'>, EditorProblem> = {
  invalid: 'invalid-rule',
  unsupported: 'unsupported',
  failed: 'save-failed',
};

/**
 * Saves one change at a time, see `makeChange`. The page stays open meanwhile. With `keepsEntries`
 * it also does when the daemon stays away, until the user closes it.
 */
export function usePolicyChange({ keepsEntries = false } = {}) {
  const { privateNetworks } = useAppContext();
  const busy = useRef(false);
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
      setSaving(true);
      setProblem(undefined);
      setIsDaemonAway(false);
      try {
        const outcome = await makeChange(
          shown,
          prepare,
          (policy) => privateNetworks.setPolicy(policy),
          () => privateNetworks.readPolicy(),
        );
        if (outcome.type === 'problem') {
          setProblem(outcome.problem);
          if (outcome.problem === 'conflict') {
            onConflict?.(outcome.policy);
          }
        } else if (outcome.type === 'error') {
          setProblem(changeProblems[outcome.error]);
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

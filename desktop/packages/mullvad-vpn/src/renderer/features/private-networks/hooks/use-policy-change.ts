import { useCallback, useRef, useState } from 'react';

import { PolicyChangeError } from '../../../../shared/private-networks/types';
import { useAppContext } from '../../../context';
import { PreparedChange } from '../utils/prepared-change';
import { EditorProblem } from '../utils/texts';

const changeProblems: Record<PolicyChangeError, EditorProblem> = {
  conflict: 'conflict',
  invalid: 'invalid-rule',
  unsupported: 'unsupported',
  failed: 'save-failed',
};

/** Saves one change at a time. A change is sent once; a failure is reported and never repeated. */
export function usePolicyChange() {
  const { privateNetworks } = useAppContext();
  const busy = useRef(false);
  const [saving, setSaving] = useState(false);
  const [problem, setProblem] = useState<EditorProblem>();

  /** Resolves to true if the settings are now as the user wanted. */
  const save = useCallback(
    async (prepared: PreparedChange): Promise<boolean> => {
      if (busy.current) {
        return false;
      }
      if (prepared.type !== 'change') {
        setProblem(prepared.type === 'problem' ? prepared.problem : undefined);
        return prepared.type === 'unchanged';
      }
      busy.current = true;
      setSaving(true);
      setProblem(undefined);
      try {
        const result = await privateNetworks.setPolicy(prepared.policy);
        if (result.type === 'error') {
          setProblem(changeProblems[result.error]);
        }
        return result.type === 'success';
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

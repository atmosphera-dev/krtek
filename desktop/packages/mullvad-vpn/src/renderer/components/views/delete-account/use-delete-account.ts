import React from 'react';

import { RoutePath } from '../../../../shared/routes';
import { useAppContext } from '../../../context';
import {
  DeleteAccountProblem,
  getNumberProblem,
  normalizeAccountNumber,
} from '../../../features/account/utils';
import { TransitionType, useHistory } from '../../../lib/history';
import { useSelector } from '../../../redux/store';

export function useDeleteAccount() {
  const history = useHistory();
  const { deleteAccount } = useAppContext();
  const accountNumber = useSelector((state) => state.account.accountNumber);
  const loggedIn = useSelector((state) => state.account.status.type === 'ok');
  const [deleting, setDeleting] = React.useState(false);
  const [problem, setProblem] = React.useState<DeleteAccountProblem>();

  // Deleting the account also logs out. The answer decides what comes next then, and a session that
  // ends for another reason leaves nothing to delete. Without an answer the session can end because
  // the account is gone, and the user has to be able to read that.
  React.useEffect(() => {
    if (!loggedIn && !deleting && problem !== 'unknown') {
      history.reset(RoutePath.main, { transition: TransitionType.pop });
    }
  }, [loggedIn, deleting, problem, history]);

  /** Resolves to true once the account is gone. */
  const confirm = React.useCallback(
    async (input: string): Promise<boolean> => {
      const typedNumber = normalizeAccountNumber(input);
      const numberProblem = getNumberProblem(typedNumber, accountNumber);
      setProblem(numberProblem);
      if (numberProblem || deleting) {
        return false;
      }
      setDeleting(true);
      // What was compared, because the current account may be another one by now.
      const result = await deleteAccount(typedNumber).catch(
        () => ({ type: 'error', error: 'failed' }) as const,
      );
      if (result.type === 'error') {
        setProblem(result.error);
        setDeleting(false);
      }
      return result.type === 'success';
    },
    [accountNumber, deleting, deleteAccount],
  );
  const clearProblem = React.useCallback(() => setProblem(undefined), []);

  return { deleting, problem, confirm, clearProblem };
}

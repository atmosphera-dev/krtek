import { sprintf } from 'sprintf-js';

import { messages } from '../../../../shared/gettext';

const DAY = 24 * 60 * 60 * 1000;

export type DeleteAccountProblem =
  | 'number-differs'
  | 'number-unknown'
  | 'unreachable'
  | 'unknown'
  | 'failed';

/** Only digits count, so that the number can also be pasted the way it is shown. */
export function normalizeAccountNumber(input: string): string {
  return input.replace(/\D/g, '');
}

/** Android's check before the account is deleted. */
export function getNumberProblem(
  input: string,
  accountNumber: string | undefined,
): DeleteAccountProblem | undefined {
  if (!accountNumber) {
    return 'number-unknown';
  }
  return normalizeAccountNumber(input) === accountNumber ? undefined : 'number-differs';
}

export function getDeleteProblemText(problem: DeleteAccountProblem): string {
  switch (problem) {
    case 'number-differs':
      return messages.gettext('Account number must match');
    case 'number-unknown':
      return messages.gettext('Unable to verify account number, please contact support');
    case 'unreachable':
      return messages.gettext('Unable to reach API');
    case 'unknown':
      return messages.gettext('The API did not answer, so the account may already be deleted');
    case 'failed':
      return messages.gettext('Failed to delete account, please contact support');
  }
}

/** What gets lost with the account. Undefined when there is no time left on it. */
export function getLostTimeText(expiry: string | undefined, now: number): string | undefined {
  if (expiry === undefined) {
    return messages.gettext('Could not display remaining days.');
  }
  const remaining = new Date(expiry).getTime() - now;
  if (remaining <= 0) {
    return undefined;
  }
  const days = Math.floor(remaining / DAY);
  return days === 0
    ? messages.pgettext('account-view', 'You will lose your remaining time.')
    : sprintf(
        messages.ngettext(
          'You will lose your remaining day.',
          'You will lose your remaining %d days.',
          days,
        ),
        days,
      );
}

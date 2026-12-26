import { formatDate, hasExpired } from '../../../../shared/account-expiry';
import { messages } from '../../../../shared/gettext';

export interface PaidUntil {
  text: string;
  outOfTime: boolean;
}

export function getPaidUntil(expiry: string | undefined, locale: string): PaidUntil {
  if (expiry === undefined) {
    return {
      text: messages.pgettext('account-view', 'Currently unavailable'),
      outOfTime: false,
    };
  } else if (hasExpired(expiry)) {
    return { text: messages.pgettext('connect-view', 'Out of time'), outOfTime: true };
  }
  return { text: formatDate(expiry, locale), outOfTime: false };
}

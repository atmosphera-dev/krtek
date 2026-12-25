export function formatAccountNumber(accountNumber: string) {
  const parts =
    accountNumber.replace(/\s+| /g, '').substring(0, 16).match(new RegExp('.{1,4}', 'g')) || [];
  return parts.join(' ');
}

// Shows only the last digits, to recognize an account by.
export function maskAccountNumber(accountNumber: string) {
  const digits = accountNumber.replace(/\s+/g, '');
  const masked = '\u2022'.repeat(Math.max(digits.length - 4, 0)) + digits.slice(-4);
  return formatAccountNumber(masked);
}

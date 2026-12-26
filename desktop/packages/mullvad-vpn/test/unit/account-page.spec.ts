import { describe, expect, it, vi } from 'vitest';

import {
  getDeleteProblemText,
  getLostTimeText,
  getNumberProblem,
  getPaidUntil,
  normalizeAccountNumber,
} from '../../src/renderer/features/account/utils';

vi.stubGlobal('window', { env: { development: false } });

const HOUR = 60 * 60 * 1000;
const DAY = 24 * HOUR;
const now = Date.UTC(2026, 11, 25, 12);
const after = (time: number) => new Date(now + time).toISOString();

describe('Paid until', () => {
  it('should be a date, out of time or unknown', () => {
    expect(getPaidUntil(new Date(Date.now() + DAY).toISOString(), 'en').outOfTime).toBe(false);
    expect(getPaidUntil(new Date(Date.now() - DAY).toISOString(), 'en')).toEqual({
      text: 'Out of time',
      outOfTime: true,
    });
    expect(getPaidUntil(undefined, 'en')).toEqual({
      text: 'Currently unavailable',
      outOfTime: false,
    });
  });
});

// The cases of Android's DeleteAccountConfirmationViewModel.kt and its tests.
describe('Delete account', () => {
  it('should only accept the number of the account', () => {
    expect(getNumberProblem('1234123412341234', '1234123412341234')).toBeUndefined();
    expect(getNumberProblem('1234 1234 1234 1234', '1234123412341234')).toBeUndefined();
    expect(getNumberProblem('123412341234123', '1234123412341234')).toBe('number-differs');
    expect(getNumberProblem('', '1234123412341234')).toBe('number-differs');
  });

  it('should never match an account number that is not known', () => {
    expect(getNumberProblem('', undefined)).toBe('number-unknown');
    expect(getNumberProblem('', '')).toBe('number-unknown');
  });

  it('should only keep digits', () => {
    expect(normalizeAccountNumber(' 12-34 ab56 ')).toBe('123456');
  });

  it('should say what is wrong', () => {
    expect(getDeleteProblemText('number-differs')).toBe('Account number must match');
    expect(getDeleteProblemText('unreachable')).toBe('Unable to reach API');
    // Nobody may think that nothing has happened.
    expect(getDeleteProblemText('unknown')).toContain('may already be deleted');
  });

  it('should warn about the time that gets lost', () => {
    expect(getLostTimeText(after(289 * DAY + HOUR), now)).toBe(
      'You will lose your remaining 289 days.',
    );
    expect(getLostTimeText(after(DAY + HOUR), now)).toBe('You will lose your remaining day.');
    expect(getLostTimeText(after(HOUR), now)).toBe('You will lose your remaining time.');
    expect(getLostTimeText(after(-HOUR), now)).toBeUndefined();
    expect(getLostTimeText(undefined, now)).toBe('Could not display remaining days.');
  });
});

import { describe, expect, it } from 'vitest';

import { maskAccountNumber } from '../../src/renderer/lib/account';
import { isAccountNumber } from '../../src/shared/utils';

describe('Account number validation', () => {
  it('Should identify valid account numbers', () => {
    // Allowed account numbers can range between 10 and 16 digits
    expect(isAccountNumber('1234567890123456')).to.be.true;
    expect(isAccountNumber('123456789012')).to.be.true;
    expect(isAccountNumber('1234567890')).to.be.true;
  });

  it('Should reject too long account number', () => {
    expect(isAccountNumber('12345678901234567')).to.be.false;
  });

  it('Should reject non-digit account numbers', () => {
    expect(isAccountNumber('123456789012345a')).to.be.false;
    expect(isAccountNumber('12345678901e')).to.be.false;
    expect(isAccountNumber('123456789a')).to.be.false;
  });

  it('Should reject too short account number', () => {
    expect(isAccountNumber('123456789')).to.be.false;
  });
});

describe('Masked account number', () => {
  it('Should show only the last four digits', () => {
    expect(maskAccountNumber('1234567890124821')).to.equal('•••• •••• •••• 4821');
    expect(maskAccountNumber('1234 5678 9012 4821')).to.equal('•••• •••• •••• 4821');
  });

  it('Should keep the groups of a shorter number', () => {
    expect(maskAccountNumber('1234567890')).to.equal('•••• ••78 90');
  });
});

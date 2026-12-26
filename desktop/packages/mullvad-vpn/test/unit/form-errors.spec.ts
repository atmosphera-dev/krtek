import { describe, expect, it } from 'vitest';

import {
  addFormError,
  getShownFormError,
  removeFormError,
} from '../../src/renderer/components/cell/form-errors';

describe('Errors of a form', () => {
  it('should show the latest one', () => {
    const ip = addFormError({}, 'ip', 'Wrong IP');
    const both = addFormError(ip, 'port', 'Wrong port');

    expect(getShownFormError({})).toBeUndefined();
    expect(getShownFormError(ip)).toBe('Wrong IP');
    expect(getShownFormError(both)).toBe('Wrong port');
    expect(getShownFormError(addFormError(both, 'ip', 'Wrong IP'))).toBe('Wrong IP');
  });

  it('should show the one that is left when another one is corrected', () => {
    const both = addFormError(addFormError({}, 'ip', 'Wrong IP'), 'port', 'Wrong port');

    expect(getShownFormError(removeFormError(both, 'port'))).toBe('Wrong IP');
    expect(removeFormError(removeFormError(both, 'port'), 'ip')).toEqual({});
  });
});

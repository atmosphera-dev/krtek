import { describe, expect, it, vi } from 'vitest';

import { createRow } from '../../../src/renderer/features/private-networks/utils/rows';
import { SplitDnsDraft } from '../../../src/renderer/features/private-networks/utils/split-dns-draft';
import {
  dropdownKeyAction,
  highlightedOption,
} from '../../../src/renderer/lib/krtek/dropdown-keys';
import { dropdownPlacement } from '../../../src/renderer/lib/krtek/dropdown-placement';
import { LeaveGuard } from '../../../src/renderer/lib/krtek/leave-guard';
import { localRuleNote } from '../../../src/renderer/lib/krtek/split-dns-notes';
import { textAfterPaste } from '../../../src/renderer/lib/krtek/text-after-paste';
import { localRule, otherRuleId, ruleId } from '../private-networks/fixtures';

describe('Leave guard', () => {
  it('should leave right away when nothing is protected', () => {
    const leave = vi.fn();
    new LeaveGuard().leave(leave);
    expect(leave).toHaveBeenCalledOnce();
  });

  it('should ask first, and leave when the user agrees', () => {
    const guard = new LeaveGuard();
    const leave = vi.fn();
    let agree: (() => void) | undefined;
    guard.protect((leave) => (agree = leave));
    guard.leave(leave);
    expect(leave).not.toHaveBeenCalled();
    guard.release();
    agree?.();
    expect(leave).toHaveBeenCalledOnce();
  });

  it('should not take away the protection of a newer editor', () => {
    const guard = new LeaveGuard();
    const stopFirst = guard.protect(vi.fn());
    const ask = vi.fn();
    const stopSecond = guard.protect(ask);
    stopFirst();
    guard.leave(vi.fn());
    expect(ask).toHaveBeenCalledOnce();
    stopSecond();
    const leave = vi.fn();
    guard.leave(leave);
    expect(leave).toHaveBeenCalledOnce();
  });
});

describe('Dropdown keys', () => {
  it('should open with the keys of a list and leave others alone', () => {
    for (const key of ['ArrowDown', 'ArrowUp', 'Enter', ' ']) {
      expect(dropdownKeyAction(key, false, 0, 3)).toEqual({ type: 'open' });
    }
    // Escape is about the page while the dropdown is closed.
    expect(dropdownKeyAction('Escape', false, 0, 3)).toBeUndefined();
    expect(dropdownKeyAction('Tab', true, 0, 3)).toBeUndefined();
  });

  it('should stay inside the list', () => {
    expect(dropdownKeyAction('ArrowDown', true, 0, 3)).toEqual({ type: 'highlight', index: 1 });
    expect(dropdownKeyAction('ArrowDown', true, 2, 3)).toEqual({ type: 'highlight', index: 2 });
    expect(dropdownKeyAction('ArrowUp', true, 0, 3)).toEqual({ type: 'highlight', index: 0 });
    expect(dropdownKeyAction('Home', true, 2, 3)).toEqual({ type: 'highlight', index: 0 });
    expect(dropdownKeyAction('End', true, 0, 3)).toEqual({ type: 'highlight', index: 2 });
  });

  it('should stay at the start when there are no options left', () => {
    for (const key of ['ArrowDown', 'ArrowUp', 'Home', 'End']) {
      expect(dropdownKeyAction(key, true, 0, 0)).toEqual({ type: 'highlight', index: 0 });
    }
  });

  it('should highlight the last option when the one after it is gone', () => {
    expect(highlightedOption(2, 3)).toBe(2);
    expect(highlightedOption(2, 1)).toBe(0);
    expect(highlightedOption(2, 0)).toBe(0);
  });

  it('should choose or close', () => {
    expect(dropdownKeyAction('Enter', true, 1, 3)).toEqual({ type: 'select', index: 1 });
    expect(dropdownKeyAction('Escape', true, 1, 3)).toEqual({ type: 'close' });
  });
});

describe('Dropdown placement', () => {
  it('should open above only when it fits there and not below', () => {
    expect(dropdownPlacement(200, 200, 400)).toBe('below');
    expect(dropdownPlacement(200, 100, 400)).toBe('above');
    expect(dropdownPlacement(200, 100, 150)).toBe('below');
  });
});

describe('Pasting into a field', () => {
  it('should keep line breaks and replace what is selected', () => {
    expect(textAfterPaste('', '10.0.0.0/8\r\n192.168.1.0/24\n', 0, 0)).toBe(
      '10.0.0.0/8\n192.168.1.0/24',
    );
    expect(textAfterPaste('abcd', 'X\nY', 1, 3)).toBe('aX\nYd');
    expect(textAfterPaste('ab', 'X', null, null)).toBe('abX');
  });
});

describe('Local network of split DNS', () => {
  const home = localRule();
  const workshop = localRule({ id: otherRuleId, cidrs: ['10.20.0.0/24'], enabled: false });
  const rules = [home, workshop];
  const draft = (change: Partial<SplitDnsDraft>): SplitDnsDraft => ({
    enabled: true,
    domains: [createRow('home.arpa')],
    resolver: '192.168.1.1',
    path: 'local',
    explicitPath: true,
    explicitLocalRule: false,
    importedResolver: false,
    strayTunnel: false,
    ...change,
  });

  it('should explain what is missing', () => {
    expect(localRuleNote(draft({}), rules)).toBeUndefined();
    expect(localRuleNote(draft({ resolver: '' }), rules)).toBe('needs-resolver');
    expect(localRuleNote(draft({ resolver: '172.16.0.1' }), rules)).toBe('not-covered');
    expect(localRuleNote(draft({ localRuleId: otherRuleId, explicitLocalRule: true }), rules)).toBe(
      'selected-not-covered',
    );
    expect(localRuleNote(draft({ resolver: '10.20.0.1' }), rules)).toBe('rule-off');
  });

  it('should have nothing to say about a tunnel', () => {
    const tunnel = draft({ path: 'tunnel', resolver: '172.16.0.1', localRuleId: ruleId });
    expect(localRuleNote(tunnel, rules)).toBeUndefined();
  });
});

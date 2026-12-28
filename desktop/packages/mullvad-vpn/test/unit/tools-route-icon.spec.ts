import { describe, expect, it } from 'vitest';

import { routeIcon } from '../../src/renderer/features/tools/utils/route-icon';

describe('Route icon', () => {
  it('should be the one that Android shows', () => {
    expect(routeIcon('wireguard')).toBe('vpn-key');
    expect(routeIcon('mullvad')).toBe('vpn-key');
    expect(routeIcon('mullvad-dns')).toBe('vpn-key');
    expect(routeIcon('local')).toBe('wifi');
    expect(routeIcon('direct')).toBe('language');
    expect(routeIcon('system-dns')).toBe('language');
    expect(routeIcon('blocked')).toBe('block');
    expect(routeIcon('unknown')).toBe('device-hub');
  });
});

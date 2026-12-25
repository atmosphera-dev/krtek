import { Page } from 'playwright';

export const createSelectors = (page: Page) => ({
  multihopSettingsButton: () => page.getByRole('button', { name: 'Multihop' }),
  daitaSettingsButton: () => page.getByRole('button', { name: 'Daita' }),
  userInterfaceButton: () => page.getByRole('button', { name: 'User interface settings' }),
  vpnSettingsButton: () => page.getByRole('button', { name: 'Mullvad settings' }),
  autoConnectButton: () => page.getByRole('button', { name: 'Auto-connect & Lockdown mode' }),
  localNetworkSharingButton: () => page.getByRole('button', { name: 'Local network sharing' }),
  splitTunnelingSettingsButton: () => page.getByRole('button', { name: 'Split tunneling' }),
});

import { Page } from 'playwright';

export const createSelectors = (page: Page) => ({
  defaultFooterText: () => page.getByText('Unable to contact the Krtek system service'),
  mullvadRunningText: () => page.getByText('Mullvad VPN is running on this computer'),
  serviceOffText: () => page.getByText('Krtek’s system service is off'),
  learnMoreButton: () => page.getByRole('button', { name: 'Learn more' }),
  tryAgainButton: () => page.getByRole('button', { name: 'Try again' }),
  detailsButton: () => page.getByRole('button', { name: 'Details' }),
  gotoSystemSettingsButton: () => page.getByRole('button', { name: 'Go to system settings' }),
});

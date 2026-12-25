import { Page } from 'playwright';

export const createSelectors = (page: Page) => ({
  settingsButton: () => page.locator('button[aria-label="Settings"]'),
  accountButton: () => page.locator('button[aria-label="Account settings"]'),
  accountPill: () => page.getByTestId('account-button'),
  timeLeftLabel: () => page.getByTestId('time-left'),
  headline: () => page.getByTestId('headline'),
  mullvadSwitch: () => page.getByTestId('mullvad-switch'),
  loginRow: () => page.getByTestId('login-row'),
  selectLocationButton: () => page.getByLabel('Select location'),
  relayHostname: () => page.getByTestId('location-row').getByTestId('row-subtitle'),
  activeFeaturesRow: () => page.getByTestId('active-features-row'),
  connectionDetailsRow: () => page.getByTestId('connection-details-row'),
  inIpLabel: () => page.getByTestId('in-ip'),
  outIpLabels: () => page.getByTestId('out-ip'),
  featureIndicators: () => page.getByTestId('feature-indicator'),
  featureIndicator: (name: string) =>
    page.getByTestId('feature-indicator').filter({ hasText: name }),
  noticeBox: () => page.getByTestId('notice-box'),
  accountNoticeTitle: () => page.getByTestId('notice-box').getByTestId('title'),
  addTimeButton: () => page.getByRole('button', { name: 'Add time' }),
  goToLoginButton: () => page.getByRole('button', { name: 'Go to login' }),
  notificationTitle: () => page.getByTestId('notificationTitle'),
  notificationSubtitle: () => page.getByTestId('notificationSubTitle'),
});

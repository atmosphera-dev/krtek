import { Page } from 'playwright';

export const createSelectors = (page: Page) => ({
  heading: () => page.getByRole('heading', { name: 'Mullvad settings' }),
  launchAppOnStartupSwitch: () => page.getByRole('switch', { name: 'Launch app on start-up' }),
  antiCensorship: () => page.getByRole('button', { name: 'Anti-censorship' }),
});

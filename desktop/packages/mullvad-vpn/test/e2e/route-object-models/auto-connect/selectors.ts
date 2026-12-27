import { Page } from 'playwright';

export const createSelectors = (page: Page) => ({
  autoConnectSwitch: () => page.getByRole('switch', { name: 'Auto-connect' }),
});

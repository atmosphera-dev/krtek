import { Page } from 'playwright';

export const createSelectors = (page: Page) => ({
  lanSwitch: () => page.getByRole('switch', { name: 'Bypass while connected' }),
});

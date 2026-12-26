import { Page } from 'playwright';

// The account button on the left has the same name as the one that logs in.
const form = (page: Page) => page.getByTestId('page-column');

export const createSelectors = (page: Page) => ({
  createNewAccountButton: () => form(page).getByRole('button', { name: 'Create new account' }),
  createNewAccountMessage: () => page.getByText('Do you want to create a new account?'),
  confirmCreateNewAccountButton: () =>
    page.getByRole('dialog').getByRole('button', { name: 'Create new account' }),

  accountHistoryItemButton: () => page.getByRole('button', { name: 'Login with account number' }),
  clearAccountHistory: () => page.getByRole('button', { name: 'Forget account number' }),
  clearAccountHistoryMessage: () =>
    page.getByText('Do you want to remove the saved account number?'),
  confirmClearAccountHistoryButton: () => page.getByRole('button', { name: 'Remove' }),

  cancelDialogButton: () => page.getByRole('button', { name: 'Cancel' }),
  loginInput: () => page.getByRole('textbox', { name: 'Account number' }),
  loginButton: () => form(page).getByRole('button', { name: 'Log in', exact: true }),
  header: () => page.getByRole('heading', { level: 1 }),
});

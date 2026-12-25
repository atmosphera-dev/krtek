import { expect } from '@playwright/test';
import { Page } from 'playwright';

import { colorTokens } from '../../../src/renderer/lib/foundations';

const NEGATIVE_COLOR = colorTokens.nosePink;
const POSITIVE_COLOR = colorTokens.hatYellow;
const NEUTRAL_COLOR = colorTokens.ink;

export async function expectDisconnected(page: Page) {
  await expectTunnelState(page, {
    label: 'Disconnected',
    color: NEGATIVE_COLOR,
    checked: false,
  });
}

export async function expectConnecting(page: Page) {
  await expectTunnelState(page, {
    label: 'Connecting...',
    color: NEUTRAL_COLOR,
    checked: true,
  });
}

export async function expectConnected(page: Page) {
  await expectTunnelState(page, {
    label: 'Connected',
    color: POSITIVE_COLOR,
    checked: true,
  });
}

export async function expectDisconnecting(page: Page) {
  await expectTunnelState(page, {
    label: 'Disconnecting...',
    color: NEGATIVE_COLOR,
    checked: true,
  });
}

export async function expectError(page: Page) {
  await expectTunnelState(page, {
    label: 'Blocked',
    color: NEGATIVE_COLOR,
    checked: true,
  });
}

interface TunnelStateContent {
  label: string;
  color: string;
  checked: boolean;
}

// Mullvad's state without WireGuard, so the headline and the row say the same.
async function expectTunnelState(page: Page, { label, color, checked }: TunnelStateContent) {
  const headline = page.getByTestId('headline');
  await expect(headline).toHaveText(label);
  await expect(headline).toHaveCSS('color', color);

  const mullvadSwitch = page.getByTestId('mullvad-switch');
  await expect(mullvadSwitch).toBeEnabled();
  await expect(mullvadSwitch).toHaveAttribute('aria-checked', `${checked}`);

  const status = mullvadSwitch.getByTestId('row-subtitle');
  await expect(status).toHaveText(label);
  await expect(status).toHaveCSS('color', color);
}

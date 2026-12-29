import { expect, test } from '@playwright/test';
import { Page } from 'playwright';

import {
  LocalForwarding,
  LocalGuard,
  LocalRuleInactiveReason,
  LocalRuleState,
  UnprotectedReason,
} from '../../../../src/shared/private-networks/types';
import { RoutePath } from '../../../../src/shared/routes';
import { minWindowSize } from '../../../../src/shared/window-size';
import { RoutesObjectModel } from '../../route-object-models';
import { MockedTestUtils, startMockedApp } from '../mocked-utils';
import {
  createHelpers,
  homeRule,
  labRule,
  positions,
  PrivateNetworksHelpers,
  tunnel,
  workshopRule,
} from './helpers';

let page: Page;
let util: MockedTestUtils;
let helpers: PrivateNetworksHelpers;

const NEW_RULE = '/local-network-sharing/rule';

test.describe('Local network sharing', () => {
  test.beforeEach(async () => {
    let app;
    ({ app, page, util } = await startMockedApp());
    helpers = createHelpers(app, page, util);
    await new RoutesObjectModel(page, util).main.waitForRoute();
  });
  test.afterEach(async () => {
    await util?.closePage();
  });

  const button = (name: string) => page.getByRole('button', { name, exact: true });
  const field = (name: string) => page.getByRole('textbox', { name, exact: true });
  const toggle = (name: string) => page.getByRole('switch', { name, exact: true });
  const dialog = () => page.getByRole('dialog');
  const rules = () => page.getByTestId('local-rule');
  const status = () => page.getByTestId('local-rules-status');

  const openList = async () => {
    await helpers.changePolicy({ enabled: true, rules: [homeRule, workshopRule, labRule] });
    await helpers.open(RoutePath.localNetworkSharing);
    await expect(rules()).toHaveCount(3);
  };

  test('Should add the first rule', async () => {
    await helpers.open(RoutePath.localNetworkSharing);
    await expect(page.getByText('Add a rule to choose local addresses.')).toBeVisible();

    await button('Add rule').click();
    await util.expectRoute(NEW_RULE);
    await field('Name').fill('Home');
    await field('Local range').fill('192.168.1.0/24');
    await button('Use connected Wi-Fi').click();
    await expect(field('Wi-Fi name')).toHaveValue('Burrow');
    await button('Save rule').click();

    await util.expectRoute(RoutePath.localNetworkSharing);
    await expect(rules()).toContainText(['Home192.168.1.0/24Wi-Fi: Burrow']);
    expect((await helpers.readPolicy()).rules).toMatchObject([
      { name: 'Home', enabled: true, cidrs: ['192.168.1.0/24'], wifiNames: homeRule.wifiNames },
    ]);
  });

  test('Should ask before turning rules on, and turn them off at once', async () => {
    await helpers.changePolicy({ rules: [homeRule] });
    await helpers.open(RoutePath.localNetworkSharing);
    const enable = toggle('Local network rules');

    await enable.click();
    await expect(dialog()).toContainText('Enable local network rules?');
    await expect(dialog()).toContainText('with Lockdown mode on');
    // Escape is the left button.
    await page.keyboard.press('Escape');
    await expect(dialog()).toBeHidden();
    await expect(enable).not.toBeChecked();
    await util.expectRoute(RoutePath.localNetworkSharing);

    await enable.click();
    await button('Enable').click();
    await expect(enable).toBeChecked();
    await expect(page.getByTestId('local-rule-state')).toHaveText('Forwarding');

    await enable.click();
    await expect(enable).not.toBeChecked();
    await expect(dialog()).toBeHidden();
  });

  test('Should change the other switches', async () => {
    await openList();
    await toggle('Excluded apps skip local rules').click();
    await expect(toggle('Excluded apps skip local rules')).not.toBeChecked();
    expect((await helpers.readPolicy()).skipLocalRulesForExcludedApps).toBe(false);

    const [allowLan] = await Promise.all([
      util.ipc.settings.setAllowLan.expect(),
      toggle('Bypass while connected').click(),
    ]);
    expect(allowLan).toBe(true);
  });

  test('Should explain how it works in place', async () => {
    await helpers.open(RoutePath.localNetworkSharing);
    await expect(page.getByText('fe80::/10')).toBeHidden();
    await button('How it works').click();
    await expect(page.getByText('fe80::/10')).toBeVisible();
    await button('How it works').click();
    await expect(page.getByText('fe80::/10')).toBeHidden();
  });

  test('Should keep every control in place when the state changes', async () => {
    await openList();
    const controls = page.getByTestId('page-column').locator('button');
    const inactive = (reason: LocalRuleInactiveReason): LocalRuleState => ({
      type: 'inactive',
      reason,
    });
    const states: Array<[LocalForwarding, LocalRuleState, UnprotectedReason?]> = [
      ['active', { type: 'forwarding' }],
      ['active', { type: 'conditions-met' }],
      ['active', inactive('no-eligible-network')],
      ['active', inactive('different-wifi')],
      ['active', inactive('observer-unavailable')],
      ['paused', inactive('waiting-for-network-details')],
      ['failed', inactive('wifi-name-unknown')],
      ['off', inactive('policy-off')],
      ['not-available', inactive('multiple-networks')],
      ['failed', inactive('no-eligible-network'), 'interrupted'],
    ];

    for (const size of [undefined, minWindowSize]) {
      if (size) {
        await helpers.setWindowSize(size);
      }
      await button('Add rule').scrollIntoViewIfNeeded();
      const expected = await positions(controls);
      expect(expected.length).toBeGreaterThan(10);
      for (const [forwarding, state, unprotected] of states) {
        await helpers.changeStatus({
          forwarding,
          unprotected,
          rules: [homeRule, workshopRule, labRule].map(({ id }) => ({ id, state })),
        });
        expect(await positions(controls), `${forwarding} ${JSON.stringify(state)}`).toEqual(
          expected,
        );
      }
      expect(await helpers.findCutOff()).toEqual([]);
    }
  });

  test('Should show why a switch could not be changed, and keep the buttons in place', async () => {
    await openList();
    await util.ipc.privateNetworks.setPolicy.handle({ type: 'error', error: 'failed' });
    const controls = page.getByTestId('page-column').locator('button');
    const before = await positions(controls);
    await toggle('Excluded apps skip local rules').click();
    await expect(status()).toHaveText('Not saved. The settings from before still apply.');
    await expect(toggle('Excluded apps skip local rules')).toBeChecked();
    expect(await positions(controls)).toEqual(before);
  });

  test('Should delete a rule after asking', async () => {
    await openList();
    await rules().nth(1).getByRole('button', { name: 'Delete' }).click();
    await expect(dialog()).toContainText('Delete “Workshop”?');
    await dialog().getByRole('button', { name: 'Cancel' }).click();
    await expect(dialog()).toBeHidden();
    await expect(rules()).toHaveCount(3);

    await rules().nth(1).getByRole('button', { name: 'Delete' }).click();
    await dialog().getByRole('button', { name: 'Delete' }).click();
    await expect(rules()).toHaveCount(2);
    await expect(dialog()).toBeHidden();
    await expect(button('Add rule')).toBeFocused();
  });

  test('Should keep asking about another rule while the first one is deleted', async () => {
    await openList();
    await helpers.holdSaving();
    await rules().nth(1).getByRole('button', { name: 'Delete' }).click();
    await dialog().getByRole('button', { name: 'Delete' }).click();
    await dialog().getByRole('button', { name: 'Cancel' }).click();
    await expect(dialog()).toBeHidden();
    await rules().nth(2).getByRole('button', { name: 'Delete' }).click();
    await expect(dialog()).toContainText('Delete “Lab”?');

    await helpers.finishSaving();
    // A question that closes fades out first.
    await positions(dialog().getByRole('button'));
    await expect(dialog()).toContainText('Delete “Lab”?');
    await expect(dialog().getByRole('button', { name: 'Delete' })).toBeVisible();
  });

  test('Should delete a rule that was changed while asking', async () => {
    await openList();
    await rules().nth(1).getByRole('button', { name: 'Delete' }).click();
    await helpers.changePolicy({
      rules: [homeRule, { ...workshopRule, cidrs: ['10.21.0.0/24'] }, labRule],
    });
    await helpers.changePolicyDuringSave({ tunnels: [tunnel] });
    await dialog().getByRole('button', { name: 'Delete' }).click();
    await expect(dialog()).toBeHidden();
    await expect(rules()).toHaveCount(2);
    // What somebody else changed is still there.
    const { rules: stored, tunnels } = await helpers.readPolicy();
    expect(stored).toEqual([homeRule, labRule]);
    expect(tunnels).toEqual([tunnel]);
  });

  test('Should use a switch in the newest settings', async () => {
    await openList();
    await helpers.changePolicyDuringSave({ rules: [homeRule] });
    await toggle('Excluded apps skip local rules').click();
    await expect(toggle('Excluded apps skip local rules')).not.toBeChecked();
    await expect(rules()).toHaveCount(1);
    expect(await helpers.readPolicy()).toMatchObject({
      skipLocalRulesForExcludedApps: false,
      rules: [homeRule],
    });
  });

  test('Should refuse wrong values and say what to use instead', async () => {
    await helpers.open(NEW_RULE);
    await field('Local range').fill('192.168.1.23/24');
    await expect(page.getByText('Enter a network and prefix length')).toBeVisible();
    await expect(button('Add range')).toBeDisabled();
    const save = button('Save rule');
    const before = await positions(save);
    await save.click();
    await expect(page.getByRole('alert')).toHaveText(
      'Check the name, local addresses and Wi-Fi names. Use 192.168.1.0/24 instead.',
    );
    expect(await positions(save)).toEqual(before);
    await field('Local range').fill('192.168.1.0/24');
    await expect(page.getByRole('alert')).toBeHidden();
    await save.click();
    await util.expectRoute(RoutePath.main);
  });

  test('Should split a pasted list, and add and remove ranges', async () => {
    await helpers.open(NEW_RULE);
    const ranges = field('Local range');
    await expect(button('Remove range 1')).toBeDisabled();
    await ranges.first().evaluate((input) => {
      const clipboardData = new DataTransfer();
      clipboardData.setData('text', '192.168.1.0/24\n10.0.0.0/8, fd00::/8\n');
      input.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true }));
    });
    await expect(ranges).toHaveCount(3);
    await expect(ranges.nth(2)).toHaveValue('fd00::/8');
    await button('Add range').click();
    await expect(ranges.nth(3)).toBeFocused();
    await expect(button('Add range')).toBeDisabled();
    await button('Remove range 2').click();
    await expect(ranges).toHaveCount(3);
    await expect(ranges.nth(1)).toHaveValue('fd00::/8');
    await expect(ranges.nth(1)).toBeFocused();
  });

  test('Should save a Wi-Fi name that is not text unchanged', async () => {
    const wifiNames = ['ff00fe'];
    await helpers.changePolicy({ rules: [{ ...homeRule, wifiNames }] });
    await helpers.open(RoutePath.localNetworkSharing);
    await expect(rules()).toContainText('Wi-Fi: ff00fe');
    await rules().getByRole('button', { name: 'Edit' }).click();
    await expect(field('Wi-Fi name')).toHaveValue('ff00fe');
    await field('Name').fill('Attic');
    await button('Save rule').click();
    await util.expectRoute(RoutePath.localNetworkSharing);
    expect((await helpers.readPolicy()).rules).toMatchObject([{ name: 'Attic', wifiNames }]);
  });

  test('Should fill in the connected Wi-Fi only when it is known', async () => {
    await helpers.open(NEW_RULE);
    await field('Local range').fill('192.168.1.0/24');
    await helpers.changeStatus({ connectedWifi: { type: 'unknown', reason: 'not-on-wifi' } });
    await button('Use connected Wi-Fi').click();
    await expect(page.getByTestId('wifi-text')).toHaveText('Not connected to Wi-Fi');
    await expect(page.getByTestId('wifi-text')).toBeInViewport({ ratio: 1 });
    // An empty name is refused, so that the rule isn't saved for every network by accident.
    await expect(field('Wi-Fi name')).toHaveValue('');
    await button('Save rule').click();
    await expect(page.getByRole('alert')).toBeVisible();
    await button('Remove Wi-Fi name').click();

    await helpers.changeStatus({ connectedWifi: { type: 'unknown', reason: 'pending' } });
    await button('Use connected Wi-Fi').click();
    await expect(page.getByTestId('wifi-text')).toHaveText('Waiting for the Wi-Fi name');
    const enabled = toggle('Enable rule');
    const before = await positions(enabled);
    await helpers.changeStatus({
      connectedWifi: { type: 'known', wifiName: workshopRule.wifiNames[0] },
    });
    await expect(field('Wi-Fi name')).toHaveValue('Shed');
    await expect(page.getByTestId('wifi-text')).toHaveText('');
    expect(await positions(enabled)).toEqual(before);
  });

  test('Should ask before losing changes, whichever way the user leaves', async () => {
    await openList();
    await rules().first().getByRole('button', { name: 'Edit' }).click();
    await expect(field('Name')).toHaveValue('Home');

    // Without changes there is nothing to ask.
    await page.getByTestId('back-button').click();
    await util.expectRoute(RoutePath.localNetworkSharing);

    await rules().first().getByRole('button', { name: 'Edit' }).click();
    await field('Name').fill('Den');
    const ways: Array<[string, () => Promise<void>]> = [
      ['Back', () => page.getByTestId('back-button').click()],
      ['Escape', () => page.keyboard.press('Escape')],
      ['Cancel', () => button('Cancel').click()],
      ['gear', () => page.getByTestId('settings-button').click()],
      ['account', () => page.getByTestId('account-button').click()],
    ];
    for (const [name, leave] of ways) {
      await leave();
      await expect(dialog(), name).toContainText('Discard changes?');
      await button('Keep editing').click();
      await expect(dialog(), name).toBeHidden();
      await expect(field('Name'), name).toHaveValue('Den');
    }

    await page.getByTestId('settings-button').click();
    await button('Discard').click();
    await util.expectRoute(RoutePath.settings);
    expect((await helpers.readPolicy()).rules[0].name).toBe('Home');
  });

  test('Should save a rule when others were changed while it was edited', async () => {
    await openList();
    await rules().first().getByRole('button', { name: 'Edit' }).click();
    await field('Name').fill('Den');
    await helpers.changePolicy({ rules: [homeRule, { ...workshopRule, enabled: false }] });
    await helpers.changePolicyDuringSave({ enabled: true });
    await button('Save rule').click();
    await util.expectRoute(RoutePath.localNetworkSharing);
    expect(await helpers.readPolicy()).toMatchObject({
      enabled: true,
      rules: [
        { ...homeRule, name: 'Den' },
        { ...workshopRule, enabled: false },
      ],
    });
  });

  test('Should ask before replacing a rule that changed while it was edited', async () => {
    await openList();
    await rules().first().getByRole('button', { name: 'Edit' }).click();
    await field('Name').fill('Den');
    await helpers.changePolicy({ rules: [{ ...homeRule, enabled: false }, workshopRule] });
    await button('Save rule').click();
    await expect(page.getByRole('alert')).toHaveText(
      'This was also changed somewhere else. Your changes are still here. Save replaces the other change.',
    );
    await expect(field('Name')).toHaveValue('Den');
    expect((await helpers.readPolicy()).rules[0].name).toBe('Home');

    await button('Save rule').click();
    await util.expectRoute(RoutePath.localNetworkSharing);
    // The whole rule is the user's now, and the rest is not touched.
    expect((await helpers.readPolicy()).rules).toEqual([
      { ...homeRule, name: 'Den' },
      workshopRule,
    ]);
  });

  test('Should save a rule when the service is back', async () => {
    await openList();
    await rules().first().getByRole('button', { name: 'Edit' }).click();
    await field('Name').fill('Den');
    await helpers.loseDaemonDuringSave();
    await button('Save rule').click();
    await util.ipc.daemon.disconnected.notify();
    await expect(page.locator('main')).toHaveAttribute('inert');
    await expect(field('Name')).toHaveValue('Den');

    // Saved before the service went away.
    const policy = await helpers.readPolicy();
    const saved = { ...policy, rules: [{ ...homeRule, name: 'Den' }, workshopRule, labRule] };
    await util.ipc.daemon.connected.notify();
    await helpers.showSettings(saved);
    // Another save would fail, so the page only closes because the change is in there.
    await helpers.endAbsence({ policy: saved, reconnected: true });
    await util.expectRoute(RoutePath.localNetworkSharing);
    await expect(rules().first()).toContainText('Den');
  });

  test('Should keep what was typed when the service stays away', async () => {
    await openList();
    await rules().first().getByRole('button', { name: 'Edit' }).click();
    await field('Name').fill('Den');
    await helpers.loseDaemonDuringSave();
    await button('Save rule').click();
    await util.ipc.daemon.disconnected.notify();
    await helpers.endAbsence({ reconnected: false });
    await expect(page.getByRole('alert')).toHaveText(
      'Krtek’s service does not answer. This may not be saved.',
    );
    await expect(field('Name')).toHaveValue('Den');

    // Without the page nothing keeps the app from the launch screen.
    await button('Cancel').click();
    await button('Discard').click();
    await util.expectRoute(RoutePath.launch);
  });

  test('Should not take changes or leave while it is saving', async () => {
    await helpers.open(NEW_RULE);
    await field('Name').fill('Home');
    await field('Local range').fill('192.168.1.0/24');
    await helpers.holdSaving();
    await button('Save rule').click();
    await expect(page.locator('main')).toHaveAttribute('inert');
    await page.getByTestId('settings-button').click();
    await page.keyboard.press('Escape');
    await expect(dialog()).toBeHidden();
    await util.expectRoute(NEW_RULE);
  });

  test('Should say that it is not available, and stay usable', async () => {
    await helpers.changePolicy({ rules: [homeRule] });
    await helpers.changeStatus({ forwarding: 'not-available', rules: [] });
    await helpers.open(RoutePath.localNetworkSharing);
    await expect(status()).toHaveText('Local forwarding is not available in this version yet.');
    await expect(page.getByTestId('local-rule-state')).toHaveText('Waiting for rule status');
    await toggle('Local network rules').click();
    await expect(dialog()).toContainText('You can add rules now.');
    await button('Enable').click();
    await expect(toggle('Local network rules')).toBeChecked();
  });

  test('Should say when it is only best effort, and keep the buttons in place', async () => {
    await openList();
    const controls = page.getByTestId('page-column').locator('button');
    const guards: Array<[LocalGuard, RegExp]> = [
      ['best-effort', /^Best effort: this system can’t tell at once/],
      ['several-cables', /^Best effort: with several cables/],
      ['system', /^$/],
      ['closed', /^$/],
    ];
    for (const size of [undefined, minWindowSize]) {
      if (size) {
        await helpers.setWindowSize(size);
      }
      const expected = await positions(controls);
      for (const [localGuard, text] of guards) {
        await helpers.changeStatus({ localGuard });
        await expect(page.getByTestId('local-guard')).toHaveText(text);
        expect(await positions(controls), localGuard).toEqual(expected);
      }
    }
  });

  test('Should say that ranges are not protected', async () => {
    await openList();
    await helpers.changeStatus({ unprotected: 'interrupted' });
    const text = /^The system refused Krtek’s firewall rules\..* can go out directly\.$/;
    await expect(status()).toHaveText(text);
    await expect(page.getByTestId('notice-text')).toHaveText(text);
    await helpers.changeStatus({ unprotected: undefined });
    await expect(status()).toHaveText(/^Local rules are ready/);
    await expect(page.getByTestId('notice-text')).toHaveCount(0);
  });

  test('Should add a rule with only the keyboard', async () => {
    await helpers.open(RoutePath.localNetworkSharing);
    await button('Add rule').focus();
    await page.keyboard.press('Enter');
    await util.expectRoute(NEW_RULE);
    await field('Name').focus();
    await page.keyboard.type('Lab');
    await page.keyboard.press('Tab');
    await page.keyboard.type('172.16.5.0/24');
    const save = button('Save rule');
    for (let i = 0; i < 12; i++) {
      if (await save.evaluate((element) => element === document.activeElement)) {
        break;
      }
      await page.keyboard.press('Tab');
    }
    await expect(save).toBeFocused();
    await page.keyboard.press('Enter');
    await util.expectRoute(RoutePath.localNetworkSharing);
    await expect(rules()).toContainText(['Lab']);
  });
});

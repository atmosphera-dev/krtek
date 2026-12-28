import { expect, test } from '@playwright/test';
import { Page } from 'playwright';

import {
  BlockedDnsReason,
  SplitDnsPolicy,
  SplitDnsState,
} from '../../../../src/shared/private-networks/types';
import { RoutePath } from '../../../../src/shared/routes';
import { defaultWindowSize, minWindowSize } from '../../../../src/shared/window-size';
import { RoutesObjectModel } from '../../route-object-models';
import { MockedTestUtils, startMockedApp } from '../mocked-utils';
import {
  createHelpers,
  homeRule,
  positions,
  PrivateNetworksHelpers,
  tunnel,
  workshopRule,
} from './helpers';

let page: Page;
let util: MockedTestUtils;
let helpers: PrivateNetworksHelpers;

const EDITOR = '/split-dns/edit';

const splitDns: SplitDnsPolicy = {
  enabled: true,
  suffixes: ['home.arpa.'],
  resolver: '192.168.1.1',
  localRuleId: homeRule.id,
  tunnel: { id: tunnel.id },
  path: 'automatic',
};

test.describe('Split DNS', () => {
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
  const connection = () => page.getByRole('combobox', { name: 'Connection' });
  const localNetwork = () => page.getByRole('combobox', { name: 'Local network' });
  const enable = () => page.getByRole('switch', { name: 'Use Split DNS' });
  const summary = () => page.getByTestId('split-dns-summary');
  const dialog = () => page.getByRole('dialog');

  const openSummary = async () => {
    await helpers.changePolicy({ rules: [homeRule, workshopRule], tunnels: [tunnel], splitDns });
    await helpers.open(RoutePath.splitDns);
    await expect(summary()).toBeVisible();
  };

  test('Should offer what it needs first, and continue after adding a rule', async () => {
    await helpers.open(RoutePath.splitDns);
    await expect(page.getByTestId('split-dns-setup')).toContainText('Set up a connection');
    await button('Import WireGuard tunnel').click();
    await util.expectRoute(RoutePath.wireGuardSettings);
    await page.getByTestId('back-button').click();
    await util.expectRoute(RoutePath.splitDns);

    await button('Add local network rule').click();
    await field('Name').fill('Home');
    await field('Local range').fill('192.168.1.0/24');
    await button('Save rule').click();
    await util.expectRoute(RoutePath.splitDns);
    await expect(page.getByText('Save turns on Split DNS.')).toBeVisible();
    await expect(connection()).toHaveText('Local network directly');
  });

  test('Should set up split DNS and turn it on', async () => {
    await helpers.changePolicy({ rules: [homeRule, workshopRule], tunnels: [tunnel] });
    await helpers.open(RoutePath.splitDns);
    const save = button('Save');
    await expect(save).toBeDisabled();
    await expect(connection()).toHaveText('Automatic');
    await expect(localNetwork()).toBeDisabled();

    await field('Domain').fill('home.arpa');
    await expect(page.getByText('Includes subdomains, like nas.home.arpa.')).toBeVisible();
    await field('DNS server IP').fill('192.168.1.1');
    await expect(localNetwork()).toHaveText('Home - Wi-Fi: Burrow');
    await save.click();

    await expect(enable()).toBeChecked();
    await expect(summary()).toContainText('home.arpa');
    await expect(summary()).toContainText('192.168.1.1');
    await expect(summary()).toContainText('Automatic');
    await expect(summary()).toContainText('Home - Wi-Fi: Burrow');
    await expect(page.getByTestId('split-dns-status')).toHaveText('Used on Wi-Fi: Burrow');
    expect((await helpers.readPolicy()).splitDns).toEqual(splitDns);
  });

  test('Should keep the button in place when it is turned off and on', async () => {
    await openSummary();
    const buttons = page.getByTestId('page-column').locator('button');
    const before = await positions(buttons);
    await enable().click();
    await expect(enable()).not.toBeChecked();
    await expect(page.getByTestId('split-dns-status')).toHaveText('');
    expect(await positions(buttons)).toEqual(before);
    await enable().click();
    await expect(enable()).toBeChecked();

    await util.ipc.privateNetworks.setPolicy.handle({ type: 'error', error: 'failed' });
    await enable().click();
    await expect(page.getByTestId('split-dns-status')).toContainText('Could not save');
    await expect(enable()).toBeChecked();
    expect(await positions(buttons)).toEqual(before);
  });

  test('Should say what keeps it from being used, and keep the button in place', async () => {
    await openSummary();
    const buttons = page.getByTestId('page-column').locator('button');
    const status = page.getByTestId('split-dns-status');
    const blocked: Array<[BlockedDnsReason, string]> = [
      [{ type: 'same-domain', domain: 'home.arpa' }, 'it is also set for home.arpa'],
      [{ type: 'one-label', entry: 'printer' }, 'would send it "printer"'],
      [{ type: 'earlier-lookups' }, 'earlier lookups could still reach it'],
    ];
    const states: Array<[SplitDnsState, string]> = [
      ['changing', 'Changing'],
      [
        'port-in-use',
        'On, but another DNS server on this computer uses port 53, so system DNS is unchanged',
      ],
      ['failed', 'Failed, trying again. The log says why'],
      ['active', 'Used on Wi-Fi: Burrow'],
    ];
    for (const size of [defaultWindowSize, minWindowSize]) {
      await helpers.setWindowSize(size);
      const before = await positions(buttons);
      for (const [splitDns, text] of states) {
        await helpers.changeStatus({ splitDns });
        await expect(status).toHaveText(text);
        expect(await positions(buttons), splitDns).toEqual(before);
      }
      for (const [reason, text] of blocked) {
        await helpers.changeStatus({ blockedDns: [reason] });
        await expect(status).toContainText(text);
        expect(await positions(buttons), reason.type).toEqual(before);
      }
      await helpers.changeStatus({ blockedDns: [] });
    }
    await helpers.changeStatus({ splitDns: 'failed' });
    await helpers.open(RoutePath.settings);
    await expect(page.getByTestId('page-column')).toContainText('Needs attention');
  });

  test('Should choose the connection with the mouse and with the keyboard', async () => {
    await openSummary();
    await button('Edit Split DNS').click();
    await util.expectRoute(EDITOR);
    const controls = page.locator('main button, main input');
    const before = await positions(controls);

    await connection().click();
    const options = page.getByRole('option');
    await expect(options).toHaveCount(3);
    await expect(options.nth(0)).toHaveAttribute('aria-selected', 'true');
    await options.filter({ hasText: 'WireGuard tunnel' }).click();
    await expect(options).toHaveCount(0);
    await expect(connection()).toHaveText('WireGuard tunnel');
    // Doesn't apply anymore, and stays where it is.
    await expect(localNetwork()).toBeDisabled();
    expect(await positions(controls)).toEqual(before);

    await connection().focus();
    await page.keyboard.press('ArrowDown');
    await expect(options).toHaveCount(3);
    // Escape closes the menu, not the page.
    await page.keyboard.press('Escape');
    await expect(options).toHaveCount(0);
    await expect(dialog()).toBeHidden();
    await page.keyboard.press('Enter');
    await page.keyboard.press('End');
    await page.keyboard.press('Enter');
    await expect(connection()).toHaveText('Local network directly');

    await button('Save').click();
    await util.expectRoute(RoutePath.splitDns);
    await expect(summary()).toContainText('Local network directly');
    expect((await helpers.readPolicy()).splitDns).toMatchObject({ path: 'local', enabled: true });
  });

  test('Should refuse wrong values', async () => {
    await openSummary();
    await button('Edit Split DNS').click();
    const domains = field('Domain');
    const save = button('Save');
    await domains.fill('home arpa');
    await expect(page.getByText('Enter a domain, like home.arpa.')).toBeVisible();
    await expect(save).toBeDisabled();
    await domains.fill('home.arpa');
    await button('Add domain').click();
    await expect(domains.nth(1)).toBeFocused();
    await domains.nth(1).fill('HOME.arpa.');
    await expect(page.getByText('This domain is already listed.').first()).toBeVisible();
    await domains.nth(1).fill('lan');
    await expect(save).toBeEnabled();

    await field('DNS server IP').fill('nas');
    await expect(page.getByText('Enter a DNS server IP, like 192.168.1.1.')).toBeVisible();
    await field('DNS server IP').fill('172.16.0.1');
    await expect(page.getByText('The selected local rule doesn’t include this IP.')).toHaveCount(0);
    await expect(page.getByText('No local rule includes this IP.')).toBeVisible();
    await expect(save).toBeDisabled();
  });

  test('Should ask before losing changes', async () => {
    await openSummary();
    await button('Edit Split DNS').click();
    await field('DNS server IP').fill('172.16.0.1');
    await button('Edit local rules').click();
    await expect(dialog()).toContainText('Discard changes?');
    await page.keyboard.press('Escape');
    await expect(dialog()).toBeHidden();
    await expect(field('DNS server IP')).toHaveValue('172.16.0.1');
    await button('Edit local rules').click();
    await button('Discard').click();
    await util.expectRoute(RoutePath.localNetworkSharing);
    expect((await helpers.readPolicy()).splitDns).toEqual(splitDns);
  });

  test('Should show a conflict before replacing newer settings', async () => {
    await openSummary();
    await button('Edit Split DNS').click();
    await field('Domain').fill('lan');
    await helpers.changePolicy({ splitDns: { ...splitDns, suffixes: ['corp.example.'] } });
    await button('Save').click();
    await expect(page.getByRole('alert')).toHaveText(
      'This was also changed somewhere else. Your changes are still here. Save replaces the other change.',
    );
    expect((await helpers.readPolicy()).splitDns.suffixes).toEqual(['corp.example.']);
    await button('Save').click();
    await util.expectRoute(RoutePath.splitDns);
    await expect(summary()).toContainText('lan');
  });

  test('Should open the editor when the saved settings are not complete', async () => {
    await helpers.changePolicy({
      rules: [homeRule],
      splitDns: { enabled: false, suffixes: ['home.arpa.'], path: 'local' },
    });
    await helpers.open(RoutePath.splitDns);
    await enable().click();
    await expect(field('DNS server IP')).toBeVisible();
    await field('DNS server IP').fill('192.168.1.1');
    await button('Save').click();
    await util.expectRoute(RoutePath.splitDns);
    await expect(enable()).toBeChecked();
  });

  test('Should repair settings that lost their connection together with a rule', async () => {
    await helpers.changePolicy({ splitDns: { ...splitDns, tunnel: undefined, path: 'local' } });
    await helpers.open(RoutePath.splitDns);
    await expect(page.getByText('need a connection')).toBeVisible();
    await button('Add local network rule').click();
    await field('Local range').fill('192.168.1');
    await button('Next').click();
    await expect(page.getByRole('alert')).toContainText('Check the name');
    await field('Local range').fill('192.168.1.0/24');
    await button('Next').click();
    await expect(page.getByText('Saving adds the local network rule')).toBeVisible();
    expect((await helpers.readPolicy()).rules).toEqual([]);

    // Going back to the rule keeps what was typed here.
    await field('Domain').fill('lan');
    await field('DNS server IP').fill('10.20.0.1');
    await button('Edit local rules').click();
    // Leaving would lose both steps, also when nothing has changed in this one.
    await button('Cancel').click();
    await expect(page.getByRole('dialog')).toContainText('Discard changes?');
    await button('Keep editing').click();
    await field('Local range').fill('10.20.0.0/24');
    await button('Next').click();
    await expect(field('Domain')).toHaveValue('lan');
    await expect(field('DNS server IP')).toHaveValue('10.20.0.1');
    await button('Save').click();
    await expect(summary()).toContainText('Local network directly');
    expect((await helpers.readPolicy()).rules).toHaveLength(1);
  });

  test('Should not replace split DNS that changed during the repair', async () => {
    const broken = { ...splitDns, tunnel: undefined, path: 'local' as const };
    await helpers.changePolicy({ splitDns: broken });
    await helpers.open(RoutePath.splitDns);
    await button('Add local network rule').click();
    await field('Local range').fill('192.168.1.0/24');
    await button('Next').click();
    await field('Domain').fill('lan');
    // A server outside of the rule offers the way back to it.
    await field('DNS server IP').fill('10.20.0.1');
    await button('Edit local rules').click();
    const changed = { ...broken, suffixes: ['other.arpa.'] };
    await helpers.changePolicy({ splitDns: changed });
    await field('Local range').fill('10.20.0.0/24');
    await button('Next').click();
    await expect(field('Domain')).toHaveValue('lan');

    await button('Save').click();
    await expect(page.getByRole('alert')).toContainText('changed');
    expect(await helpers.readPolicy()).toMatchObject({ splitDns: changed, rules: [] });
  });

  test('Should show what is chosen when a menu is taller than the page', async () => {
    const rules = Array.from({ length: 20 }, (_, index) => ({
      ...homeRule,
      id: `00000000-0000-0000-0000-0000000001${String(index).padStart(2, '0')}`,
      name: `Home ${index}`,
    }));
    const chosen = rules[rules.length - 1];
    await helpers.changePolicy({
      rules,
      tunnels: [tunnel],
      splitDns: { ...splitDns, localRuleId: chosen.id, path: 'local' },
    });
    await helpers.setWindowSize(minWindowSize);
    await helpers.open(EDITOR);
    await localNetwork().click();
    await expect(page.getByRole('option', { selected: true })).toContainText(chosen.name);
    await expect(page.getByRole('option', { selected: true })).toBeInViewport({ ratio: 1 });
  });

  test('Should fit in the smallest window', async () => {
    await helpers.setWindowSize(minWindowSize);
    await openSummary();
    expect(await helpers.findCutOff()).toEqual([]);
    await button('Edit Split DNS').click();
    await util.expectRoute(EDITOR);
    expect(await helpers.findCutOff()).toEqual([]);
    await connection().click();
    // The page scrolls until all of the menu can be seen.
    await expect(page.getByRole('option').last()).toBeInViewport({ ratio: 1 });
    expect(await helpers.findCutOff()).toEqual([]);
  });
});

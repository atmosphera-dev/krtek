import { execSync } from 'node:child_process';

import { expect, test } from '@playwright/test';
import { Page } from 'playwright';

import { RoutePath } from '../../../../../src/shared/routes';
import { RoutesObjectModel } from '../../../route-object-models';
import { TestUtils } from '../../../utils';
import { startInstalledApp } from '../../installed-utils';
import { autoStartPathExists } from './helpers';

let page: Page;
let util: TestUtils;
let routes: RoutesObjectModel;

test.describe('VPN settings', () => {
  const startup = async () => {
    ({ page, util } = await startInstalledApp());
    routes = new RoutesObjectModel(page, util);

    await routes.main.waitForRoute();
    await routes.main.gotoSettings();
    await routes.settings.gotoVpnSettings();
  };

  test.beforeAll(async () => {
    await startup();
  });

  test.afterAll(async () => {
    await util?.closePage();
  });

  test('Should focus header heading on load', async () => {
    const heading = routes.vpnSettings.selectors.heading();
    await expect(heading).toBeFocused();
  });

  test.describe('Launch on startup and auto-connect', () => {
    // Auto-connect is on a page of its own. Ends on the VPN settings again.
    const setAutoConnect = async (enable: boolean) => {
      await routes.vpnSettings.goBackToRoute(RoutePath.settings);
      await routes.settings.gotoAutoConnect();
      await routes.autoConnect.setAutoConnectSwitch(enable);
      await expect(routes.autoConnect.getAutoConnectSwitch()).toBeChecked({ checked: enable });
      await routes.autoConnect.goBackToRoute(RoutePath.settings);
      await routes.settings.gotoVpnSettings();
    };

    test.afterEach(async () => {
      await setAutoConnect(false);

      await routes.vpnSettings.setLaunchAppOnStartupSwitch(false);
      const launchOnStartupSwitch = routes.vpnSettings.getLaunchAppOnStartupSwitch();
      await expect(launchOnStartupSwitch).not.toBeChecked();
    });

    test.describe('Launch app on start-up', () => {
      test('Should be enabled when switch is clicked', async () => {
        if (process.platform === 'linux') {
          expect(autoStartPathExists()).toBeFalsy();
        }

        await routes.vpnSettings.setLaunchAppOnStartupSwitch(true);
        const launchOnStartupSwitch = routes.vpnSettings.getLaunchAppOnStartupSwitch();
        await expect(launchOnStartupSwitch).toBeChecked();

        if (process.platform === 'linux') {
          expect(autoStartPathExists()).toBeTruthy();
        }
      });

      test('Should not enable cli auto-connect when enabled alone', async () => {
        await routes.vpnSettings.setLaunchAppOnStartupSwitch(true);

        const cliAutoConnect = execSync('mullvad auto-connect get').toString();
        expect(cliAutoConnect).toContain('off');
      });
    });

    test.describe('Auto-connect', () => {
      test('Should be enabled when switch is clicked', async () => {
        await setAutoConnect(true);
      });

      test('Should not enable cli auto-connect when enabled alone', async () => {
        await setAutoConnect(true);
        const cliAutoConnect = execSync('mullvad auto-connect get').toString();
        expect(cliAutoConnect).toContain('off');
      });
    });

    test('Should enable cli auto-connect when both launch app on start-up and auto-connect are enabled', async () => {
      await routes.vpnSettings.setLaunchAppOnStartupSwitch(true);
      await setAutoConnect(true);

      const launchOnStartupSwitch = routes.vpnSettings.getLaunchAppOnStartupSwitch();
      await expect(launchOnStartupSwitch).toBeChecked();

      const cliAutoConnect = execSync('mullvad auto-connect get').toString();
      expect(cliAutoConnect).toContain('on');
    });
  });

  test.describe('LAN settings', () => {
    const expectLocalNetworkSharing = async (checked: boolean, cliState: 'allow' | 'block') => {
      const lanSwitch = routes.localNetworkSharing.getLanSwitch();
      if (checked) {
        await expect(lanSwitch).toBeChecked();
      } else {
        await expect(lanSwitch).not.toBeChecked();
      }
      const cliStateOutput = execSync('mullvad lan get').toString();
      expect(cliStateOutput).toContain(cliState);
    };

    const expectLocalNetworkSharingEnabled = async () => {
      await expectLocalNetworkSharing(true, 'allow');
    };

    const expectLocalNetworkSharingDisabled = async () => {
      await expectLocalNetworkSharing(false, 'block');
    };

    const disableLocalNetworkSharing = async () => {
      const lanSwitch = routes.localNetworkSharing.getLanSwitch();
      if (await lanSwitch.isChecked()) {
        await lanSwitch.click();
      }
      await expectLocalNetworkSharingDisabled();
    };

    test.beforeAll(async () => {
      await routes.vpnSettings.goBackToRoute(RoutePath.settings);
      await routes.settings.gotoLocalNetworkSharing();
      // Ensure local network sharing is disabled before starting the tests
      await disableLocalNetworkSharing();
    });

    test.afterEach(async () => {
      await disableLocalNetworkSharing();
    });

    test('Should be enabled when switch is clicked', async () => {
      await expectLocalNetworkSharingDisabled();

      const lanSwitch = routes.localNetworkSharing.getLanSwitch();
      await lanSwitch.click();

      await expectLocalNetworkSharingEnabled();
    });
  });
});

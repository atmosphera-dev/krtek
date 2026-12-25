import { Page } from 'playwright';

import { RoutePath } from '../../../../src/shared/routes';
import { TestUtils } from '../../utils';
import { createSelectors } from './selectors';

export class MainRouteObjectModel {
  readonly page: Page;
  readonly utils: TestUtils;
  readonly selectors: ReturnType<typeof createSelectors>;

  constructor(page: Page, util: TestUtils) {
    this.page = page;
    this.utils = util;
    this.selectors = createSelectors(page);
  }

  async waitForRoute() {
    await this.utils.expectRoute(RoutePath.main);
  }

  async gotoSettings() {
    await this.selectors.settingsButton().click();
    await this.utils.expectRoute(RoutePath.settings);
  }

  async gotoSelectLocation() {
    await this.selectors.selectLocationButton().click();
    await this.utils.expectRoute(RoutePath.selectLocation);
  }

  async gotoAccount() {
    await this.selectors.accountButton().click();
    await this.utils.expectRoute(RoutePath.account);
  }

  async gotoConnectionDetails() {
    await this.selectors.connectionDetailsRow().click();
    await this.utils.expectRoute(RoutePath.connectionDetails);
  }

  async gotoActiveFeatures() {
    await this.selectors.activeFeaturesRow().click();
    await this.utils.expectRoute(RoutePath.activeFeatures);
  }

  async gotoLogin() {
    await this.selectors.loginRow().click();
    await this.utils.expectRoute(RoutePath.login);
  }

  async gotoAddTime() {
    await this.selectors.addTimeButton().click();
    await this.utils.expectRoute(RoutePath.expired);
  }

  async toggleMullvad() {
    await this.selectors.mullvadSwitch().click();
  }

  getAccountNoticeTitle() {
    return this.selectors.accountNoticeTitle();
  }

  getRelayHostname() {
    return this.selectors.relayHostname();
  }

  getInIp() {
    return this.selectors.inIpLabel();
  }

  getOutIps() {
    return this.selectors.outIpLabels();
  }

  getNotificationTitle() {
    return this.selectors.notificationTitle();
  }

  getNotificationSubtitle() {
    return this.selectors.notificationSubtitle();
  }
}

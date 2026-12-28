import { expect, Locator, test } from '@playwright/test';
import path from 'path';
import { Page } from 'playwright';

import { ISplitTunnelingApplication } from '../../../src/shared/application-types';
import { RoutePath } from '../../../src/shared/routes';
import { RoutesObjectModel } from '../route-object-models';
import { MockedTestUtils, startMockedApp } from './mocked-utils';

let page: Page;
let util: MockedTestUtils;
let routes: RoutesObjectModel;

const applications: Array<ISplitTunnelingApplication> = [
  { name: 'microsoft edge', absolutepath: '/path/to/program/msedge.exe', deletable: false },
  {
    name: 'windows media player legacy',
    absolutepath: '/path/to/program/wmplayer.exe',
    deletable: false,
  },
  {
    name: 'mission control',
    absolutepath: '/path/to/program/missioncontrol.app',
    deletable: false,
  },
];

const waitForAnimations = () =>
  page.evaluate(async () => {
    await Promise.allSettled(document.getAnimations().map(({ finished }) => finished));
  });

// Notes where the element is in every frame until it is stopped.
const recordTops = async (locator: Locator) => {
  const recording = await locator.evaluateHandle((element) => {
    const recording = { frames: 0, tops: new Set<number>(), running: true };
    const record = () => {
      recording.frames++;
      recording.tops.add(Math.round(element.getBoundingClientRect().top));
      if (recording.running) {
        requestAnimationFrame(record);
      }
    };
    record();
    return recording;
  });

  return () =>
    recording.evaluate((recording) => {
      recording.running = false;
      return { frames: recording.frames, tops: [...recording.tops] };
    });
};

// Set CAPTURE_DIR to save pictures.
const capture = async (name: string) => {
  if (process.env.CAPTURE_DIR) {
    await waitForAnimations();
    await page.screenshot({ path: path.join(process.env.CAPTURE_DIR, `800x640-${name}.png`) });
  }
};

const startup = async (postLaunch?: () => Promise<void>) => {
  ({ page, util } = await startMockedApp());
  routes = new RoutesObjectModel(page, util);

  await util.expectRoute(RoutePath.main);

  await postLaunch?.();

  await routes.main.gotoSettings();
  await routes.settings.gotoSplitTunnelingSettings();
};

test.describe('Windows and macOS split tunneling', () => {
  if (process.platform === 'linux') {
    test.skip();
  }

  test.afterAll(async () => {
    await util?.closePage();
  });

  test.beforeAll(async () => {
    await startup(async () => {
      await util.ipc.macOsSplitTunneling.needFullDiskPermissions.handle(false);
      await util.ipc.splitTunneling.getApplications.handle({ fromCache: false, applications });
    });
  });

  test('List of split applications should be empty', async () => {
    const splitList = routes.splitTunnelingSettings.selectors.splitApplicationsList();
    const nonSplitList = routes.splitTunnelingSettings.selectors.nonSplitApplicationsList();
    await expect(splitList).toHaveText('None');
    await expect(nonSplitList).toBeVisible();
    await capture('split-tunneling-empty');
  });

  test('Should say that a search found none of the split applications', async () => {
    const splitList = routes.splitTunnelingSettings.selectors.splitApplicationsList();
    const nonSplitList = routes.splitTunnelingSettings.selectors.nonSplitApplicationsList();
    const buttons = routes.splitTunnelingSettings.selectors.applicationButtonsInList;
    await routes.splitTunnelingSettings.fillSearchInput('edge');
    await expect(splitList).toHaveText('No result for edge.');
    // The list loses rows that come back while they are still being removed.
    await expect(buttons(nonSplitList)).toHaveCount(1);
    await routes.splitTunnelingSettings.clearSearchInput();
    await expect(splitList).toHaveText('None');
    await expect(buttons(nonSplitList)).toHaveCount(applications.length);
  });

  test('Should keep the list of all applications in place when the first one is split', async () => {
    const splitList = routes.splitTunnelingSettings.selectors.splitApplicationsList();
    const nonSplitList = routes.splitTunnelingSettings.selectors.nonSplitApplicationsList();
    const buttons = routes.splitTunnelingSettings.selectors.applicationButtonsInList;
    // The rows only grow and shrink with animations.
    await util.setReducedMotion('no-preference');
    const stopRecording = await recordTops(nonSplitList);

    await util.ipc.splitTunneling[''].notify(applications.slice(1, 2));
    await expect(buttons(nonSplitList)).toHaveCount(applications.length - 1);
    await waitForAnimations();
    await capture('split-tunneling-first');

    await util.ipc.splitTunneling[''].notify([]);
    await expect(buttons(splitList)).toHaveCount(0);
    await expect(splitList).toHaveText('None');
    await waitForAnimations();

    const { frames, tops } = await stopRecording();
    await util.setReducedMotion('reduce');
    // Guards against recording nothing.
    expect(frames).toBeGreaterThan(5);
    expect(tops).toHaveLength(1);
  });

  applications.forEach((application, index, applications) => {
    test(`App should split ${application.name}`, async () => {
      const splitList = routes.splitTunnelingSettings.selectors.splitApplicationsList();
      const nonSplitList = routes.splitTunnelingSettings.selectors.nonSplitApplicationsList();

      const splitApplication = routes.splitTunnelingSettings.selectors.applicationInList(
        splitList,
        application.name,
      );
      const nonSplitApplication = routes.splitTunnelingSettings.selectors.applicationInList(
        nonSplitList,
        application.name,
      );

      await expect(splitApplication).not.toBeVisible();
      await expect(nonSplitApplication).toBeVisible();

      await Promise.all([
        util.ipc.splitTunneling.addApplication.expect(),
        routes.splitTunnelingSettings.toggleApplication(nonSplitApplication),
      ]);
      await util.ipc.splitTunneling[''].notify(applications.slice(0, index + 1));

      await expect(splitApplication).toBeVisible();
      await expect(nonSplitApplication).not.toBeVisible();

      await expect(
        routes.splitTunnelingSettings.selectors.applicationButtonsInList(splitList),
      ).toHaveCount(index + 1);
    });
  });

  test('List of split applications should be visible', async () => {
    const splitList = routes.splitTunnelingSettings.selectors.splitApplicationsList();
    const nonSplitList = routes.splitTunnelingSettings.selectors.nonSplitApplicationsList();
    await expect(splitList).toBeVisible();
    await expect(nonSplitList).not.toBeVisible();
  });

  applications.forEach((application, index, applications) => {
    test(`App should unsplit ${application.name}`, async () => {
      const splitList = routes.splitTunnelingSettings.selectors.splitApplicationsList();
      const nonSplitList = routes.splitTunnelingSettings.selectors.nonSplitApplicationsList();

      const splitApplication = routes.splitTunnelingSettings.selectors.applicationInList(
        splitList,
        application.name,
      );
      const nonSplitApplication = routes.splitTunnelingSettings.selectors.applicationInList(
        nonSplitList,
        application.name,
      );

      await expect(splitApplication).toBeVisible();
      await expect(nonSplitApplication).not.toBeVisible();

      await Promise.all([
        util.ipc.splitTunneling.removeApplication.expect(),
        routes.splitTunnelingSettings.toggleApplication(splitApplication),
      ]);
      await util.ipc.splitTunneling[''].notify(applications.slice(index + 1));

      await expect(splitApplication).not.toBeVisible();
      await expect(nonSplitApplication).toBeVisible();

      await expect(
        routes.splitTunnelingSettings.selectors.applicationButtonsInList(splitList),
      ).toHaveCount(applications.length - index - 1);
    });
  });
});

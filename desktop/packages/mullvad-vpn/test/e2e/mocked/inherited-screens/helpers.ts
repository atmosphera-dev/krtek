import { JSHandle, Page } from 'playwright';

import { ILinuxSplitTunnelingApplication } from '../../../../src/shared/application-types';
import { ErrorStateCause, IDevice } from '../../../../src/shared/daemon-rpc-types';
import { RoutePath } from '../../../../src/shared/routes';
import { RoutesObjectModel } from '../../route-object-models';
import { MockedTestUtils } from '../mocked-utils';

export interface Screen {
  name: string;
  // Opens the screen from the main screen.
  open: () => Promise<void>;
}

const created = new Date('2026-12-01T12:00:00');

export const devices: IDevice[] = [
  { id: '1234', name: 'testing mole', created },
  { id: '2', name: 'quiet whale', created },
  { id: '3', name: 'exceptionally verbose underground tunneling mole', created },
  { id: '4', name: 'happy seagull', created },
  { id: '5', name: 'brave lemon', created },
];

const applications: ILinuxSplitTunnelingApplication[] = [
  'Files',
  'Firefox',
  'An application with a name that is much longer than the names of other applications',
  'Terminal',
].map((name) => ({
  absolutepath: `/${name}`,
  exec: name,
  name,
  type: 'Application',
  icon: '',
  warning: name === 'Terminal' ? 'launches-elsewhere' : undefined,
}));

export const createScreens = (page: Page, routes: RoutesObjectModel, util: MockedTestUtils) => {
  const clickButton = async (name: string, route: RoutePath) => {
    await page.getByTestId('page-column').getByRole('button', { name }).click();
    await util.expectRoute(route);
  };

  const openVpnSettings = async () => {
    await routes.main.gotoSettings();
    await routes.settings.gotoVpnSettings();
  };
  const openAntiCensorship = async () => {
    await openVpnSettings();
    await routes.vpnSettings.gotoAntiCensorship();
  };
  const openUserInterfaceSettings = async () => {
    await routes.main.gotoSettings();
    await routes.settings.gotoUserInterfaceSettings();
  };
  const openApiAccess = async () => {
    await routes.main.gotoSettings();
    await clickButton('API access', RoutePath.apiAccessMethods);
  };
  const openServerIpOverride = async () => {
    await openVpnSettings();
    await clickButton('Server IP override', RoutePath.settingsImport);
  };
  const openAppInfo = async () => {
    await routes.main.gotoSettings();
    await clickButton('App info', RoutePath.appInfo);
  };
  // Settings opens support in the browser. Only a notice about an error leads to this page.
  const openProblemReport = async () => {
    await util.ipc.tunnel[''].notify({
      state: 'error',
      details: { cause: ErrorStateCause.setDnsError },
    });
    await page.getByRole('button', { name: 'Troubleshoot' }).click();
    await page.getByRole('button', { name: 'Send problem report' }).click();
    await util.expectRoute(RoutePath.problemReport);
    await util.ipc.tunnel[''].notify({ state: 'disconnected', lockedDown: false });
  };

  const mockData = async () => {
    await util.ipc.splitTunneling.getSupported.handle(true);
    await util.ipc.linuxSplitTunneling.getApplications.handle(applications);
    await util.ipc.account.listDevices.handle(devices);
  };

  const screens: Screen[] = [
    { name: 'select-location', open: () => routes.main.gotoSelectLocation() },
    {
      name: 'filter',
      open: async () => {
        await routes.main.gotoSelectLocation();
        await routes.selectLocation.gotoFilter();
      },
    },
    { name: 'vpn-settings', open: openVpnSettings },
    { name: 'anti-censorship', open: openAntiCensorship },
    {
      name: 'wireguard-port',
      open: async () => {
        await openAntiCensorship();
        await routes.antiCensorship.gotoWireguardPort();
      },
    },
    {
      name: 'lwo',
      open: async () => {
        await openAntiCensorship();
        await routes.antiCensorship.gotoLwoSettings();
      },
    },
    {
      name: 'udp-over-tcp',
      open: async () => {
        await openAntiCensorship();
        await routes.antiCensorship.gotoUdpOverTcpSettings();
      },
    },
    {
      name: 'shadowsocks',
      open: async () => {
        await openAntiCensorship();
        await routes.antiCensorship.gotoShadowSocksSettings();
      },
    },
    { name: 'server-ip-override', open: openServerIpOverride },
    {
      name: 'server-ip-text-import',
      open: async () => {
        await openServerIpOverride();
        await clickButton('Import via text', RoutePath.settingsTextImport);
      },
    },
    {
      name: 'daita',
      open: async () => {
        await routes.main.gotoSettings();
        await routes.settings.gotoDaitaSettings();
      },
    },
    {
      name: 'multihop',
      open: async () => {
        await routes.main.gotoSettings();
        await routes.settings.gotoMultihopSettings();
      },
    },
    ...(process.platform === 'linux'
      ? [
          {
            name: 'split-tunneling',
            open: async () => {
              await routes.main.gotoSettings();
              await routes.settings.gotoSplitTunnelingSettings();
              await page.getByTestId('linux-applications').waitFor();
            },
          },
        ]
      : []),
    { name: 'api-access', open: openApiAccess },
    {
      name: 'api-access-add',
      open: async () => {
        await openApiAccess();
        await page.getByRole('button', { name: 'Add', exact: true }).click();
      },
    },
    { name: 'user-interface', open: openUserInterfaceSettings },
    {
      name: 'language',
      open: async () => {
        await openUserInterfaceSettings();
        await routes.userInterfaceSettings.gotoSelectLanguage();
      },
    },
    {
      name: 'manage-devices',
      open: async () => {
        await routes.main.gotoAccount();
        await clickButton('Manage devices', RoutePath.manageDevices);
        await page.getByText('Quiet Whale').waitFor();
      },
    },
    { name: 'app-info', open: openAppInfo },
    {
      name: 'changelog',
      open: async () => {
        await openAppInfo();
        await clickButton('What’s new', RoutePath.changelog);
      },
    },
    { name: 'problem-report', open: openProblemReport },
  ];

  return { mockData, screens };
};

// What is wrong with the page in the right column. It has to use the width that the design gives it.
export const findLayoutProblems = (page: Page) =>
  page.evaluate(() => {
    const compact = window.innerWidth < 720 || window.innerHeight < 560;
    const MARGIN_LEFT = compact ? 4 : 8;
    const MARGIN_RIGHT = compact ? 16 : 24;

    const problems = new Set<string>();
    const column = document.querySelector('[data-testid="page-column"]')!;
    const { left, right, bottom } = column.getBoundingClientRect();
    const contentLeft = left + MARGIN_LEFT;
    const contentRight = right - MARGIN_RIGHT;

    const describe = (element: Element) => {
      const text = element.textContent?.trim().slice(0, 40);
      return `<${element.tagName.toLowerCase()}> "${text}"`;
    };

    const isBlue = (color: string) => {
      const [red, green, blue, alpha = 1] = (color.match(/[\d.]+/g) ?? []).map(Number);
      return alpha > 0 && blue > red + 8 && blue > green;
    };

    let contents = 0;
    for (const element of Array.from(column.querySelectorAll('*'))) {
      if (!element.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) {
        continue;
      }
      // The slides of a carousel are next to each other, and all but one of them are hidden.
      if (element.closest('[data-carousel-slide][aria-hidden="true"]')) {
        continue;
      }

      const style = getComputedStyle(element);
      const box = element.getBoundingClientRect();
      if (element.closest('svg') || box.width === 0 || box.height === 0) {
        continue;
      }

      for (const property of ['color', 'backgroundColor', 'borderTopColor'] as const) {
        if (isBlue(style[property])) {
          problems.add(`${describe(element)} has a blue ${property}: ${style[property]}`);
        }
      }

      const isCarousel = element.querySelector(':scope > [data-carousel-slide]') !== null;
      const scrolls = !isCarousel && (style.overflowX === 'auto' || style.overflowX === 'scroll');
      if (scrolls && element.scrollWidth > element.clientWidth) {
        problems.add(`${describe(element)} scrolls sideways`);
      }

      // Text and controls, but not the boxes that they are in, which can be as wide as the column.
      const hasText = Array.from(element.childNodes).some(
        (node) => node.nodeType === Node.TEXT_NODE && node.textContent?.trim(),
      );
      if (hasText || element.matches('button, input, textarea, img, [role="option"]')) {
        contents++;
        if (box.left < contentLeft - 0.5 || box.right > contentRight + 0.5) {
          problems.add(
            `${describe(element)} is at ${box.left}-${box.right}, outside of ${contentLeft}-${contentRight}`,
          );
        }
      }

      if (hasText && !element.matches('textarea, input')) {
        const cut = element.scrollWidth > element.clientWidth + 1 && style.display !== 'inline';
        if (cut && style.overflowX !== 'visible' && style.textOverflow !== 'ellipsis') {
          problems.add(`${describe(element)} is cut off`);
        }
      }
    }

    // The bar with the buttons of a form has to be on the screen without scrolling.
    const footer = column.querySelector('[data-testid="page-footer"]');
    if (footer && footer.getBoundingClientRect().bottom > bottom + 0.5) {
      problems.add('the buttons at the bottom are not on the screen');
    }

    for (const popup of Array.from(document.querySelectorAll('dialog[open]'))) {
      if (
        popup.scrollHeight > popup.clientHeight + 1 ||
        popup.scrollWidth > popup.clientWidth + 1
      ) {
        problems.add(`the menu or dialog ${describe(popup)} is cut off`);
      }
    }

    if (contents < 2) {
      problems.add('the page is empty');
    }
    return [...problems];
  });

interface FocusedControl {
  description: string;
  inPage: boolean;
  outlined: boolean;
  onScreen: boolean;
  // Had the focus before in this walk.
  repeated: boolean;
}

// `visited` keeps the elements themselves, because two controls can have the same name.
const getFocusedControl = (page: Page, visited: JSHandle<Set<Element>>): Promise<FocusedControl> =>
  page.evaluate((visited) => {
    const element = document.activeElement ?? document.body;
    const repeated = visited.has(element);
    visited.add(element);
    const column = document.querySelector('[data-testid="page-column"]')!;
    const { top, bottom } = column.getBoundingClientRect();
    const box = element.getBoundingClientRect();

    // A field in a form is outlined together with its label.
    const outlined = [element, element.closest('label')].some((candidate) => {
      if (!candidate) {
        return false;
      }
      const style = getComputedStyle(candidate);
      const transparent = /, 0\)$/.test(style.outlineColor);
      return style.outlineStyle !== 'none' && parseFloat(style.outlineWidth) > 0 && !transparent;
    });

    return {
      description: `<${element.tagName.toLowerCase()}> "${
        element.getAttribute('aria-label') ?? element.textContent?.trim().slice(0, 40)
      }"`,
      inPage: column.contains(element),
      outlined,
      onScreen: box.bottom > top && box.top < bottom,
      repeated,
    };
  }, visited);

// Goes through the page with the Tab key only. Returns what can be reached and what is wrong with it.
export const walkWithKeyboard = async (
  page: Page,
  waitForTransitions: () => Promise<void>,
  maxControls = 80,
) => {
  const reached: string[] = [];
  const problems: string[] = [];
  const visited = await page.evaluateHandle(() => new Set<Element>());
  let left = false;

  for (let i = 0; i < maxControls; i++) {
    await page.keyboard.press('Tab');
    await waitForTransitions();
    const { description, inPage, outlined, onScreen, repeated } = await getFocusedControl(
      page,
      visited,
    );
    if (inPage) {
      if (repeated) {
        problems.push(`the focus goes back to ${description} and never leaves the page`);
        break;
      }
      reached.push(description);
      if (!outlined) {
        problems.push(`${description} doesn't show that it is focused`);
      }
      if (!onScreen) {
        problems.push(`${description} is focused but not on the screen`);
      }
    } else if (reached.length > 0) {
      left = true;
      break;
    }
  }

  await visited.dispose();
  if (reached.length > 0 && !left && problems.length === 0) {
    problems.push(`the focus is still in the page after ${maxControls} controls`);
  }

  return { reached, problems };
};

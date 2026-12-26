import { sprintf } from 'sprintf-js';

import { InternalLink } from '../../renderer/components/InternalLink';
import { formatHtml } from '../../renderer/lib/html-formatter';
import { strings } from '../constants';
import { TunnelState } from '../daemon-rpc-types';
import { messages } from '../gettext';
import { RoutePath } from '../routes';
import {
  InAppNotification,
  InAppNotificationProvider,
  SystemNotification,
  SystemNotificationCategory,
  SystemNotificationProvider,
  SystemNotificationSeverityType,
} from './notification';

interface LockdownModeNotificationContext {
  tunnelState: TunnelState;
  lockdownModeSetting: boolean;
  hasExcludedApps: boolean;
  loggedOut: boolean;
}

// How to get out of it. Mullvad can only be turned on with a login.
export function getLockdownModeText(loggedOut: boolean): string {
  const lockdownModeSettingName = messages.pgettext('vpn-settings-view', 'Lockdown mode');
  const text = loggedOut
    ? // TRANSLATORS: Shown while Lockdown mode blocks the internet and the user is logged out.
      // TRANSLATORS: Available placeholder:
      // TRANSLATORS: %(lockdownModeSettingName)s - The translation of "Lockdown mode"
      messages.pgettext(
        'in-app-notifications',
        'Turn off <a>%(lockdownModeSettingName)s</a>, or log in and turn on Mullvad, to unblock the internet.',
      )
    : // TRANSLATORS: Shown while Lockdown mode blocks the internet and Mullvad is off.
      // TRANSLATORS: Available placeholder:
      // TRANSLATORS: %(lockdownModeSettingName)s - The translation of "Lockdown mode"
      messages.pgettext(
        'in-app-notifications',
        'Turn on Mullvad, or turn off <a>%(lockdownModeSettingName)s</a>, to unblock the internet.',
      );
  return sprintf(text, { lockdownModeSettingName });
}

export class LockdownModeNotificationProvider
  implements InAppNotificationProvider, SystemNotificationProvider
{
  public constructor(private context: LockdownModeNotificationContext) {}

  public mayDisplay() {
    return (
      (this.context.tunnelState.state === 'disconnecting' && this.context.lockdownModeSetting) ||
      (this.context.tunnelState.state === 'disconnected' && this.context.tunnelState.lockedDown)
    );
  }

  public getSystemNotification(): SystemNotification {
    const message = messages.pgettext('notifications', 'Lockdown mode active, connection blocked');

    return {
      message,
      severity: SystemNotificationSeverityType.info,
      category: SystemNotificationCategory.tunnelState,
    };
  }

  public getInAppNotification(): InAppNotification {
    let subtitle = getLockdownModeText(this.context.loggedOut);

    if (this.context.hasExcludedApps) {
      subtitle = `${subtitle} ${sprintf(
        messages.pgettext(
          'notifications',
          'The apps excluded with %(splitTunneling)s might not work properly right now.',
        ),
        { splitTunneling: strings.splitTunneling.toLowerCase() },
      )}`;
    }

    const formattedSubtitle = formatHtml(subtitle, {
      a: (value) => (
        <InternalLink to={RoutePath.autoConnect} variant="labelTinySemiBold">
          <InternalLink.Text>{value}</InternalLink.Text>
        </InternalLink>
      ),
    });

    return {
      indicator: 'warning',
      title: messages.pgettext('in-app-notifications', 'BLOCKING INTERNET'),
      subtitle: formattedSubtitle,
    };
  }
}
